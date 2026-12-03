//! Programs run on this computer, with process lifetime owned by a worker.

use std::{
    io::{Read, Write},
    process::{ChildStderr, ChildStdin, ChildStdout},
    sync::Arc,
    thread,
    time::Duration,
};

use futures::{FutureExt, channel::oneshot, executor::block_on, select};
use nocterm_session::{
    ConnectionSource, ErrorTail, ExecError, ExecFuture, ExecOutput, ExecRequest, ExecSink,
    HostExec, Session, ShellLaunch, TerminalRequest,
};

mod admission;
mod process;
mod stop;
use admission::{Admission, Permit};
use stop::Stop;
#[cfg(all(test, unix))]
mod tests;

const READ_BUFFER: usize = 16 * 1024;
const ERROR_GRACE: Duration = Duration::from_millis(200);

/// One explicitly shared native-command admission owner.
#[derive(Clone, Debug, Default)]
pub struct LocalExec {
    admission: Arc<Admission>,
}

pub(crate) struct ScopedLocalExec {
    source: nocterm_session::ConnectionSource,
    executor: LocalExec,
}
impl ScopedLocalExec {
    pub(crate) fn new(source: nocterm_session::ConnectionSource) -> Self {
        Self {
            source,
            executor: LocalExec::default(),
        }
    }
}
impl HostExec for LocalExec {
    fn exec(&self, request: ExecRequest) -> ExecFuture<ExecOutput> {
        execute(request, Default::default(), self.admission.clone())
    }
    fn terminal(&self, request: TerminalRequest) -> Session {
        terminal(request, Default::default())
    }
}
impl HostExec for ScopedLocalExec {
    fn exec(&self, request: ExecRequest) -> ExecFuture<ExecOutput> {
        execute(
            request,
            self.source.clone(),
            self.executor.admission.clone(),
        )
    }
    fn terminal(&self, request: TerminalRequest) -> Session {
        terminal(request, self.source.clone())
    }
}
fn execute(
    request: ExecRequest,
    source: nocterm_session::ConnectionSource,
    admission: Arc<Admission>,
) -> ExecFuture<ExecOutput> {
    source.clone().guard(async move {
        let permit = admission.reserve()?;
        let (ready, started) = oneshot::channel();
        spawn("nocterm-exec-start", move || {
            if !ready.is_canceled() {
                let _ = ready.send(start(request, source, permit));
            }
        })?;
        started
            .await
            .map_err(|error| ExecError::Failed(error.to_string()))?
    })
}
fn terminal(request: TerminalRequest, source: nocterm_session::ConnectionSource) -> Session {
    let launch = ShellLaunch {
        program: Some(request.program.program),
        args: request.program.args,
        integration: false,
        ..ShellLaunch::default()
    };
    crate::open_scoped(launch, false, request.term, request.size, source)
}

fn start(
    request: ExecRequest,
    source: nocterm_session::ConnectionSource,
    permit: Arc<Permit>,
) -> Result<ExecOutput, ExecError> {
    source.check()?;
    let mut process = process::Process::spawn(&request, &source)?;
    let (Some(stdout), Some(stderr)) = (process.stdout(), process.stderr()) else {
        return Err(ExecError::Failed("no output pipe".into()));
    };
    let stopped = Arc::new(Stop::new());
    if let (Some(input), Some(stdin)) = (request.stdin, process.stdin()) {
        write_input(
            stdin,
            input,
            source.clone(),
            stopped.clone(),
            permit.clone(),
        )
        .inspect_err(|_| stopped.signal())?;
    }
    let (sink, output) = ExecOutput::channel_with_source(source.clone());
    let sink = Arc::new(sink);
    let drained = read_output(stdout, sink.clone(), stopped.clone(), permit.clone())
        .inspect_err(|_| stopped.signal())?;
    let errors =
        read_errors(stderr, stopped.clone(), permit.clone()).inspect_err(|_| stopped.signal())?;
    let failed = stopped.clone();
    spawn("nocterm-exec-wait", move || {
        let _permit = permit;
        let natural = wait_for_leader(&mut process, &source, &sink);
        let status = process.stop().filter(|_| natural);
        stopped.signal();
        block_on(async {
            select! {
                _ = drained.fuse() => (),
                () = sink.closed().fuse() => (),
            }
        });
        let tail = errors.recv_timeout(ERROR_GRACE).unwrap_or_default();
        sink.finish(tail.exit(status));
    })
    .inspect_err(|_| failed.signal())?;
    Ok(output)
}

fn wait_for_leader(
    process: &mut process::Process,
    source: &ConnectionSource,
    sink: &ExecSink,
) -> bool {
    // Descendants can keep both pipes open after the leader exits.
    #[cfg(target_os = "linux")]
    if !source.is_restricted()
        && let Some(exited) = block_on(wait_for_pidfd(process, sink))
    {
        return exited;
    }

    // Restricted sources have synchronous guards without a revocation signal.
    let mut pause = Duration::from_millis(1);
    while !sink.is_closed() && source.check().is_ok() {
        match process.exited() {
            Ok(true) => return true,
            Ok(false) => {
                thread::sleep(pause);
                pause = (pause * 2).min(Duration::from_millis(100));
            }
            Err(_) => return false,
        }
    }
    false
}

#[cfg(target_os = "linux")]
async fn wait_for_pidfd(process: &mut process::Process, sink: &ExecSink) -> Option<bool> {
    use std::io;

    let descriptor = async_io::Async::new_nonblocking(process.pidfd().ok()?).ok()?;
    futures::select_biased! {
        () = sink.closed().fuse() => Some(false),
        observed = descriptor.read_with(|_| {
            if process.exited()? {
                Ok(())
            } else {
                Err(io::ErrorKind::WouldBlock.into())
            }
        }).fuse() => observed.ok().map(|()| !sink.is_closed()),
    }
}

fn write_input(
    mut stdin: ChildStdin,
    input: Vec<u8>,
    source: nocterm_session::ConnectionSource,
    stopped: Arc<Stop>,
    permit: Arc<Permit>,
) -> Result<(), ExecError> {
    #[cfg(unix)]
    process::nonblocking(&stdin)?;
    spawn("nocterm-exec-in", move || {
        let _permit = permit;
        let mut remaining = input.as_slice();
        while !remaining.is_empty() && source.check().is_ok() && !stopped.is_signalled() {
            match stdin.write(&remaining[..remaining.len().min(1024)]) {
                Ok(0) => break,
                Ok(n) => remaining = &remaining[n..],
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    stopped.wait_writable(&stdin)
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
    })
}

fn read_output(
    mut stdout: ChildStdout,
    sink: Arc<ExecSink>,
    stopped: Arc<Stop>,
    permit: Arc<Permit>,
) -> Result<oneshot::Receiver<()>, ExecError> {
    #[cfg(unix)]
    process::nonblocking(&stdout)?;
    let (finished, drained) = oneshot::channel();
    spawn("nocterm-exec-out", move || {
        let _permit = permit;
        let mut buffer = vec![0; READ_BUFFER];
        loop {
            match stdout.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => {
                    if !block_on(sink.send(buffer[..read].to_vec())) {
                        break;
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    if stopped.is_signalled() || sink.is_closed() {
                        break;
                    }
                    stopped.wait_readable(&stdout);
                }
                Err(_) => break,
            }
        }
        drop(finished);
    })?;
    Ok(drained)
}

fn read_errors(
    mut stderr: ChildStderr,
    stopped: Arc<Stop>,
    permit: Arc<Permit>,
) -> Result<std::sync::mpsc::Receiver<ErrorTail>, ExecError> {
    #[cfg(unix)]
    process::nonblocking(&stderr)?;
    let (send, errors) = std::sync::mpsc::channel();
    spawn("nocterm-exec-err", move || {
        let _permit = permit;
        let mut tail = ErrorTail::default();
        let mut buffer = [0; 1024];
        loop {
            match stderr.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => tail.push(&buffer[..read]),
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    if stopped.is_signalled() {
                        break;
                    }
                    stopped.wait_readable(&stderr);
                }
                Err(_) => break,
            }
        }
        let _ = send.send(tail);
    })?;
    Ok(errors)
}

fn spawn(name: &str, body: impl FnOnce() + Send + 'static) -> Result<(), ExecError> {
    thread::Builder::new()
        .name(name.into())
        .spawn(body)
        .map(drop)
        .map_err(|error| ExecError::Failed(error.to_string()))
}
