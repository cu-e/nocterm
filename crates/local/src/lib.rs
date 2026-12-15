//! Native local PTY, structured commands, detached external editors and the local wall clock.
//! Owns: native launch, bounded I/O, exclusive pinned output logs, process ownership and
//! reading the system time and time zone.
//! Does not own: session contracts, filesystem traversal, editor selection or views.
//! Ports used: session channels. Ports provided: Transport, HostExec, ProgramOpener,
//! recording::OutputLogFactory, nocterm_core::clock::WallClock (`SystemClock`). Output-log
//! operations run only on their caller executor.
//! Settings section: local options are composed by the app. Globals: none.
//! Linux PTY reads and writes wait for readiness, owner closure or the owned leader's pidfd;
//! kernels denying pidfds and other platforms retain bounded process-status polling.
//! Invariants: PTY/exec cancellation owns process cleanup; external editors instead
//! retain a bounded independent wait owner and survive receipt/application exit.

#[cfg(not(target_os = "linux"))]
use std::time::Duration;
use std::{
    io::{Read, Write},
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use futures::{FutureExt, executor::block_on, select};
use nocterm_session::{
    CloseReason, Command, ConnectRequest, Event, PtySize, Session, SessionError, ShellLaunch,
    Transport,
};
use portable_pty::{CommandBuilder, PtySize as NativeSize, native_pty_system};

mod clock;
mod exec;
mod integration;
mod program_opener;
#[cfg(target_os = "linux")]
mod readiness;
mod recording;

pub use clock::SystemClock;
pub use exec::LocalExec;
pub use program_opener::{LocalProgramOpener, MAX_OPEN_PROGRAMS};
pub use recording::LocalOutputLogFactory;

/// A local shell factory, configured when a new terminal is opened.
#[derive(Clone, Debug)]
pub struct LocalTransport(pub ShellLaunch);

impl LocalTransport {
    /// Carries native launch preparation to the existing startup worker.
    pub fn prepared(
        launch: ShellLaunch,
        preparation: Option<Arc<dyn nocterm_session::ShellLaunchPreparation>>,
    ) -> Arc<dyn Transport> {
        Arc::new(PreparedLocalTransport {
            launch,
            preparation,
        })
    }
}
struct PreparedLocalTransport {
    launch: ShellLaunch,
    preparation: Option<Arc<dyn nocterm_session::ShellLaunchPreparation>>,
}
impl Transport for PreparedLocalTransport {
    fn open(&self, request: ConnectRequest) -> Session {
        self.open_with(request, Default::default())
    }
    fn open_with(
        &self,
        request: ConnectRequest,
        options: nocterm_session::ConnectionOpenOptions,
    ) -> Session {
        open_prepared(
            self.launch.clone(),
            false,
            request.term,
            request.size,
            options.source().clone(),
            self.preparation.clone(),
        )
    }
}

impl Transport for LocalTransport {
    fn open(&self, request: ConnectRequest) -> Session {
        open(self.0.clone(), false, request.term, request.size)
    }
    fn open_with(
        &self,
        request: ConnectRequest,
        options: nocterm_session::ConnectionOpenOptions,
    ) -> Session {
        open_scoped(
            self.0.clone(),
            false,
            request.term,
            request.size,
            options.source().clone(),
        )
    }
}

/// A command PTY with the host environment and platform PTY metadata only.
/// Used for authentication commands whose credentials must not inherit ambient values.
#[derive(Clone, Debug)]
pub struct IsolatedLocalTransport(pub ShellLaunch);
impl Transport for IsolatedLocalTransport {
    fn open(&self, request: ConnectRequest) -> Session {
        open(self.0.clone(), true, request.term, request.size)
    }
    fn open_with(
        &self,
        request: ConnectRequest,
        options: nocterm_session::ConnectionOpenOptions,
    ) -> Session {
        open_scoped(
            self.0.clone(),
            true,
            request.term,
            request.size,
            options.source().clone(),
        )
    }
}

/// Starts `launch` on a new PTY, on a thread of its own.
fn open(launch: ShellLaunch, isolated: bool, term: String, pty: PtySize) -> Session {
    open_scoped(launch, isolated, term, pty, Default::default())
}
fn open_scoped(
    launch: ShellLaunch,
    isolated: bool,
    term: String,
    pty: PtySize,
    source: nocterm_session::ConnectionSource,
) -> Session {
    open_prepared(launch, isolated, term, pty, source, None)
}

fn open_prepared(
    launch: ShellLaunch,
    isolated: bool,
    term: String,
    pty: PtySize,
    source: nocterm_session::ConnectionSource,
    preparation: Option<Arc<dyn nocterm_session::ShellLaunchPreparation>>,
) -> Session {
    if let Err(error) = source.check() {
        return Session::failed(error.into());
    }
    if let Err(error) = launch.validate() {
        return Session::failed(SessionError::InvalidLaunch(error));
    }
    let (session, driver) = nocterm_session::channel_with_source(None, source.clone());
    let session = session.with_exec(Arc::new(exec::ScopedLocalExec::new(source)));
    thread::spawn(move || {
        if driver.closed().now_or_never().is_some() {
            block_on(driver.emit(Event::Closed(CloseReason::ClosedByUser)));
            return;
        }
        let prepared = driver
            .source()
            .check()
            .map_err(SessionError::from)
            .and_then(|()| {
                let launch = match preparation {
                    Some(preparation) => preparation
                        .prepare(launch)
                        .map_err(SessionError::InvalidLaunch)?,
                    None => launch,
                };
                launch.validate().map_err(SessionError::InvalidLaunch)?;
                Ok(launch)
            });
        let launch = match prepared {
            Ok(launch) => launch,
            Err(error) => {
                block_on(driver.emit(Event::Closed(CloseReason::Failed(error))));
                return;
            }
        };
        if let Err(error) = start(launch, isolated, term, pty, driver.clone()) {
            let error = match error {
                LaunchError::Source(error) => SessionError::Source(error),
                other => SessionError::Other(other.to_string()),
            };
            block_on(driver.emit(Event::Closed(CloseReason::Failed(error))));
        }
    });
    session
}

fn size(s: PtySize) -> NativeSize {
    NativeSize {
        rows: s.rows,
        cols: s.cols,
        pixel_width: s.pixel_width,
        pixel_height: s.pixel_height,
    }
}

#[derive(Debug, thiserror::Error)]
enum LaunchError {
    #[error(transparent)]
    Source(#[from] nocterm_session::ConnectionSourceError),
    #[error("native PTY error: {0}")]
    Pty(String),
    #[cfg(unix)]
    #[error("native PTY has no file descriptor")]
    MissingFd,
    #[cfg(unix)]
    #[error("file descriptor control error: {0}")]
    Fcntl(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[cfg(target_os = "linux")]
    #[error(transparent)]
    Descriptor(#[from] filedescriptor::Error),
}

/// Set the native PTY defaults before applying explicit session overrides.
fn advertise_terminal(command: &mut CommandBuilder) {
    // Headless launchers suppress color for their own captured output. A new
    // interactive PTY is independent of that output stream.
    if command.get_env("TERM") == Some(std::ffi::OsStr::new("dumb")) {
        command.env_remove("NO_COLOR");
    }
    command.env("COLORTERM", "truecolor");
    // Codex selects the graphics protocol before sending any probes.
    // Keep TERM usable with stock terminfo.
    command.env("TERM_PROGRAM", "nocterm-kitty-graphics");
    command.env_remove("TERM_PROGRAM_VERSION");
}

#[expect(clippy::too_many_lines, reason = "predates the limit")]
fn start(
    launch: ShellLaunch,
    isolated: bool,
    term: String,
    pty: PtySize,
    driver: nocterm_session::SessionDriver,
) -> Result<(), LaunchError> {
    driver.source().check()?;
    let pair = native_pty_system()
        .openpty(size(pty))
        .map_err(|e| LaunchError::Pty(e.to_string()))?;
    let program = launch.program.clone().unwrap_or_else(default_shell);
    let mut command = CommandBuilder::new(&program);
    if isolated {
        command.env_clear();
    } else {
        advertise_terminal(&mut command);
    }
    let integration = if launch.integration && launch.args.is_empty() {
        prepare_integration(&program, &mut command)?
    } else {
        None
    };
    if integration.is_none() {
        command.args(&launch.args);
    }
    if let Some(cwd) = launch.cwd.clone().or_else(home) {
        command.cwd(cwd);
    }
    command.env("TERM", term);
    for (key, value) in &launch.env {
        command.env(key, value);
    }
    #[cfg(unix)]
    nonblocking(pair.master.as_ref())?;
    let mut reader = pair
        .master
        .try_clone_reader()
        .map_err(|e| LaunchError::Pty(e.to_string()))?;
    let mut writer = pair
        .master
        .take_writer()
        .map_err(|e| LaunchError::Pty(e.to_string()))?;
    #[cfg(target_os = "linux")]
    let (mut readiness, close_wake) = readiness::Readiness::new(pair.master.as_ref())?;
    driver.source().check()?;
    if driver.closed().now_or_never().is_some() {
        block_on(driver.emit(Event::Closed(CloseReason::ClosedByUser)));
        return Ok(());
    }
    let mut child = pair
        .slave
        .spawn_command(command)
        .map_err(|e| LaunchError::Pty(e.to_string()))?;
    #[cfg(unix)]
    let child_pid = child.process_id();
    drop(pair.slave);
    let master = Arc::new(Mutex::new(pair.master));
    let mut killer = child.clone_killer();
    let mut close_killer = child.clone_killer();
    #[cfg(unix)]
    let shell_group = child_pid.map(|pid| pid as i32);
    #[cfg(not(unix))]
    let shell_group = None;
    #[cfg(target_os = "linux")]
    if let Err(error) = readiness.observe_exit(child.process_id()) {
        let mut failed_killer = child.clone_killer();
        kill_process(failed_killer.as_mut(), &master, shell_group);
        let _ = child.wait();
        return Err(error.into());
    }
    #[cfg(target_os = "linux")]
    let readiness = Arc::new(readiness);
    #[cfg(target_os = "linux")]
    let write_readiness = readiness.clone();
    let (done_tx, done_rx) = async_channel::bounded::<()>(1);
    let command_driver = driver.clone();
    let closed_by_user = Arc::new(AtomicBool::new(false));
    let closing = closed_by_user.clone();
    let close_driver = driver.clone();
    let close_done = done_rx.clone();
    let close_flag = closed_by_user.clone();
    let close_master = master.clone();
    let command_master = master.clone();
    thread::spawn(move || {
        // Dropping this pipe wakes a readiness wait even when a descendant
        // still holds the slave and killing the shell produces no PTY EOF.
        #[cfg(target_os = "linux")]
        let _wake = close_wake;
        let requested = block_on(async {
            select! {
                _ = close_driver.closed().fuse() => true,
                _ = close_done.recv().fuse() => false,
            }
        });
        if requested {
            close_flag.store(true, Ordering::Release);
            kill_process(close_killer.as_mut(), &close_master, shell_group);
        }
    });
    thread::spawn(move || {
        #[cfg(target_os = "linux")]
        let wait_writable =
            || write_readiness.wait_writable(command_driver.source().is_restricted());
        #[cfg(not(target_os = "linux"))]
        let wait_writable = || {
            thread::sleep(Duration::from_millis(10));
            Ok(())
        };
        loop {
            let (finished, next) = block_on(async {
                select! {
                    command = command_driver.next_command().fuse() => (false, command),
                    _ = done_rx.recv().fuse() => (true, None),
                }
            });
            if finished {
                break;
            }
            match next {
                Some(Command::Input(bytes)) => {
                    if let Err(error) = write_input(
                        writer.as_mut(),
                        &bytes,
                        &command_driver,
                        &done_rx,
                        wait_writable,
                    ) {
                        if error.kind() != std::io::ErrorKind::Interrupted && !done_rx.is_closed() {
                            kill_process(killer.as_mut(), &command_master, shell_group);
                        }
                        break;
                    }
                }
                Some(Command::Resize(s)) => {
                    if command_driver.source().check().is_err() {
                        break;
                    }
                    let _ = command_master
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .resize(size(s));
                }
                Some(Command::Close) | None => {
                    closing.store(true, Ordering::Release);
                    kill_process(killer.as_mut(), &command_master, shell_group);
                    break;
                }
            }
        }
    });
    if !block_on(driver.emit(Event::Connected)) {
        let mut disconnected_killer = child.clone_killer();
        kill_process(disconnected_killer.as_mut(), &master, shell_group);
    }
    let mut buffer = [0; 8192];
    #[cfg(target_os = "linux")]
    let mut read_failure = None;
    loop {
        // Closing is independent of slave EOF: a disowned/HUP-ignoring
        // background job can legitimately retain the terminal descriptor.
        if driver.closed().now_or_never().is_some() {
            closed_by_user.store(true, Ordering::Release);
            let mut read_killer = child.clone_killer();
            kill_process(read_killer.as_mut(), &master, shell_group);
            break;
        }
        match reader.read(&mut buffer) {
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                // The owned shell can also exit normally while a background
                // job retains the slave; stop after its buffered output drains.
                if child.try_wait()?.is_some() {
                    done_tx.close();
                    break;
                }
                #[cfg(target_os = "linux")]
                if let Err(error) = readiness.wait_readable() {
                    read_failure = Some(error);
                    let mut failed_killer = child.clone_killer();
                    kill_process(failed_killer.as_mut(), &master, shell_group);
                    break;
                }
                #[cfg(not(target_os = "linux"))]
                thread::sleep(Duration::from_millis(10));
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Ok(0) | Err(_) => break,
            Ok(count) => {
                let delivered = block_on(async {
                    select! {
                        emitted = driver.emit(Event::Output(buffer[..count].to_vec())).fuse() => emitted,
                        _ = driver.closed().fuse() => {
                            closed_by_user.store(true, Ordering::Release);
                            false
                        },
                    }
                });
                if !delivered {
                    let mut output_killer = child.clone_killer();
                    kill_process(output_killer.as_mut(), &master, shell_group);
                    break;
                }
            }
        }
    }
    let exit = child.wait()?;
    done_tx.close();
    // Keep ephemeral scripts alive until the shell has exited.
    drop(integration);
    #[cfg(target_os = "linux")]
    if let Some(error) = read_failure {
        return Err(error.into());
    }
    block_on(
        driver.emit(Event::Closed(if closed_by_user.load(Ordering::Acquire) {
            CloseReason::ClosedByUser
        } else {
            CloseReason::Exited(Some(exit.exit_code()))
        })),
    );
    Ok(())
}

#[cfg(unix)]
fn nonblocking(master: &dyn portable_pty::MasterPty) -> Result<(), LaunchError> {
    use nix::fcntl::{FcntlArg, OFlag, fcntl};
    let fd = master.as_raw_fd().ok_or(LaunchError::MissingFd)?;
    let flags = fcntl(fd, FcntlArg::F_GETFL).map_err(|e| LaunchError::Fcntl(e.to_string()))?;
    fcntl(
        fd,
        FcntlArg::F_SETFL(OFlag::from_bits_retain(flags) | OFlag::O_NONBLOCK),
    )
    .map_err(|e| LaunchError::Fcntl(e.to_string()))?;
    Ok(())
}

fn write_input(
    writer: &mut dyn Write,
    bytes: &[u8],
    driver: &nocterm_session::SessionDriver,
    done: &async_channel::Receiver<()>,
    wait_writable: impl Fn() -> std::io::Result<()>,
) -> std::io::Result<()> {
    let mut offset = 0;
    while offset < bytes.len() {
        if done.is_closed() || driver.closed().now_or_never().is_some() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Interrupted,
                "PTY closed",
            ));
        }
        driver.source().check().map_err(std::io::Error::other)?;
        match writer.write(&bytes[offset..]) {
            Ok(0) => return Err(std::io::ErrorKind::WriteZero.into()),
            Ok(count) => offset += count,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                wait_writable()?;
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    loop {
        if done.is_closed() || driver.closed().now_or_never().is_some() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Interrupted,
                "PTY closed",
            ));
        }
        driver.source().check().map_err(std::io::Error::other)?;
        match writer.flush() {
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                wait_writable()?;
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            result => return result,
        }
    }
}

fn kill_process(
    killer: &mut dyn portable_pty::ChildKiller,
    master: &Mutex<Box<dyn portable_pty::MasterPty + Send>>,
    shell_group: Option<i32>,
) {
    // Job control changes the foreground group after launch. Query the live
    // terminal at close; this short metadata lock never surrounds PTY writes.
    #[cfg(unix)]
    let foreground = master
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .process_group_leader();
    #[cfg(unix)]
    let process_groups = [foreground, shell_group];
    #[cfg(unix)]
    for group in process_groups.into_iter().flatten() {
        use nix::{
            sys::signal::{Signal, killpg},
            unistd::Pid,
        };
        let _ = killpg(Pid::from_raw(group), Signal::SIGKILL);
    }
    #[cfg(not(unix))]
    let _ = (master, shell_group);
    let _ = killer.kill();
}

fn home() -> Option<String> {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .ok()
}

/// The OS user's configured shell, with a conventional platform fallback.
pub fn default_shell() -> String {
    if cfg!(windows) {
        std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into())
    } else {
        std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into())
    }
}

fn prepare_integration(
    program: &str,
    command: &mut CommandBuilder,
) -> Result<Option<tempfile::TempDir>, std::io::Error> {
    let stem = Path::new(program)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let Some((name, script)) = integration::bundled(stem) else {
        return Ok(None);
    };
    let directory = tempfile::tempdir()?;
    let path = directory.path().join(name);
    std::fs::write(&path, script)?;
    match stem {
        "bash" => {
            command.args(["--rcfile", &path.to_string_lossy(), "-i"]);
        }
        "zsh" => {
            std::fs::write(
                directory.path().join(".zshenv"),
                "__nocterm_temp_zdotdir=$ZDOTDIR\nif [[ -n $NOCTERM_ORIGINAL_ZDOTDIR ]]; then ZDOTDIR=$NOCTERM_ORIGINAL_ZDOTDIR; else unset ZDOTDIR; fi\n[[ -f ${ZDOTDIR:-$HOME}/.zshenv ]] && source \"${ZDOTDIR:-$HOME}/.zshenv\"\nNOCTERM_ORIGINAL_ZDOTDIR=${ZDOTDIR:-}\nZDOTDIR=$__nocterm_temp_zdotdir\n",
            )?;
            command.env(
                "NOCTERM_ORIGINAL_ZDOTDIR",
                std::env::var("ZDOTDIR").unwrap_or_default(),
            );
            command.env("ZDOTDIR", directory.path());
            command.arg("-i");
        }
        "fish" => {
            command.args([
                "-i",
                "-C",
                &format!(
                    "source {}",
                    nocterm_session::quote_posix(&path.to_string_lossy())
                ),
            ]);
        }
        _ => {
            command.args([
                "-NoExit",
                "-Command",
                &format!(
                    ". {}",
                    nocterm_session::quote_powershell(&path.to_string_lossy())
                ),
            ]);
        }
    }
    Ok(Some(directory))
}

#[cfg(test)]
mod tests;
