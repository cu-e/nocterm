//! File requests crossing the terminal bridge and the window's reply provider.

use std::{
    rc::Rc,
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};

use futures::{FutureExt as _, channel::mpsc};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext, WeakEntity};
use nocterm_plugin_api::{
    ContributionContext, Event, HostError, Kind, LocalId, Zone,
    capability::files::{FILE_TIMEOUT_MS, FileAnswer, FileReply, MAX_FILE_REQUESTS, ServeFiles},
};
use nocterm_plugin_host::{
    Call, HostPorts, PluginHost,
    test_support::{MemoryData, MemoryPackages, MemoryRecords, Script, ScriptedRuntime, package},
};
use nocterm_plugin_model::PluginId;
use nocterm_plugin_ports::{Apply, PluginProviders};
use nocterm_session::Session;

use super::super::{
    PluginTerminals, Tab, TerminalsHandle, drive, forward_lines, fs::PluginFs, serve_files,
};
use crate::shell_setup::user_plugin_panel::TerminalBars;

const FILE_TIMEOUT: Duration = Duration::from_millis(FILE_TIMEOUT_MS as u64);
const TERMINAL: &str = "files";

struct Bridge {
    host: Entity<PluginHost>,
    script: Script,
    terminals: Rc<PluginTerminals>,
    plugin: PluginId,
    call: Call,
    providers: PluginProviders,
}

impl Bridge {
    fn new(cx: &mut TestAppContext) -> Self {
        cx.add_empty_window();
        let window: AnyWindowHandle = cx.windows()[0];
        let script = Script::new();
        let host = cx.new(|_| {
            PluginHost::new(HostPorts {
                records: MemoryRecords::new(),
                data: MemoryData::new(),
                packages: MemoryPackages::new(),
                runtime: ScriptedRuntime::new(&script),
                net: None,
            })
        });
        let plugin = host
            .update(cx, |host, cx| host.install(package(1), &[], cx))
            .unwrap();
        cx.run_until_parked();
        let terminals = PluginTerminals::new(
            window,
            WeakEntity::new_invalid(),
            Rc::new(|_, _, _, _| Ok(())),
            host.downgrade(),
            TerminalBars::new(WeakEntity::new_invalid(), false),
        );
        let providers =
            PluginProviders::new().with_serve_files(Rc::new(TerminalsHandle::new(&terminals)));
        terminals.bind(providers.clone());
        let call = Call {
            window: window.window_id(),
            plugin: plugin.clone(),
            local: LocalId::parse("board").unwrap(),
            context: ContributionContext {
                kind: Kind::Panel,
                zone: Zone::Center,
            },
            in_focus: false,
            terminal: None,
        };
        Self {
            host,
            script,
            terminals,
            plugin,
            call,
            providers,
        }
    }

    fn open(&self, cx: &mut TestAppContext) -> Session {
        self.open_holding_lines(cx).0
    }

    fn open_holding_lines(&self, cx: &mut TestAppContext) -> (Session, mpsc::Sender<String>) {
        let (fs, asked) = PluginFs::channel();
        let (typed, lines) = mpsc::channel(1);
        let hold_lines = typed.clone();
        let (output, written) = mpsc::channel(1);
        let (session, driver) = nocterm_session::channel(Some(Arc::new(fs)));
        let alive = Arc::new(AtomicBool::new(true));
        let executor = cx.executor();
        let tab_alive = alive.clone();
        let clock = executor.clone();
        executor
            .spawn(async move {
                drive(driver, written, typed, tab_alive, clock).await;
                drop(output);
            })
            .detach();
        let tab = Tab {
            host: self.host.downgrade(),
            call: self.call.clone(),
            providers: self.providers.clone(),
            terminal: TERMINAL.into(),
            alive,
        };
        cx.update(|cx| {
            serve_files(tab.clone(), asked, self.terminals.waiting.clone(), cx);
            forward_lines(tab, lines, self.terminals.waiting.clone(), cx);
        });
        (session, hold_lines)
    }

    fn requests(&self) -> Vec<u32> {
        self.script
            .events()
            .into_iter()
            .filter_map(|event| match event {
                Event::FileRequest { request, .. } => Some(request),
                _ => None,
            })
            .collect()
    }

    fn reply(&self, request: u32, cx: &mut TestAppContext) -> Result<(), HostError> {
        let handle = TerminalsHandle::new(&self.terminals);
        cx.update(|cx| {
            Apply::<ServeFiles>::apply(
                &handle,
                &self.plugin,
                FileReply {
                    terminal: TERMINAL.into(),
                    request,
                    answer: FileAnswer::Listed(Vec::new()),
                },
                cx,
            )
        })
    }
}

#[gpui_kit::test]
fn the_plugin_file_bridge_bounds_live_requests_and_reuses_an_answered_slot(
    cx: &mut TestAppContext,
) {
    let bridge = Bridge::new(cx);
    let tab = bridge.open(cx);
    let fs = tab.fs().unwrap();
    let mut pending: Vec<_> = (0..MAX_FILE_REQUESTS).map(|_| fs.read_dir("/")).collect();
    for reply in &mut pending {
        assert!(reply.as_mut().now_or_never().is_none());
    }
    cx.run_until_parked();
    let mut excess = fs.read_dir("/excess");
    let refused = excess.as_mut().now_or_never();
    cx.run_until_parked();
    assert_eq!(bridge.requests().len(), MAX_FILE_REQUESTS);
    assert!(
        refused
            .or_else(|| excess.as_mut().now_or_never())
            .unwrap()
            .is_err()
    );

    let first = bridge.requests()[0];
    bridge.reply(first, cx).unwrap();
    assert!(
        pending[0]
            .as_mut()
            .now_or_never()
            .unwrap()
            .unwrap()
            .is_empty()
    );
    let mut admitted = fs.read_dir("/admitted");
    assert!(admitted.as_mut().now_or_never().is_none());
    cx.run_until_parked();
    assert_eq!(bridge.requests().len(), MAX_FILE_REQUESTS + 1);
    let newest = *bridge.requests().last().unwrap();
    bridge.reply(newest, cx).unwrap();
    assert!(
        admitted
            .as_mut()
            .now_or_never()
            .unwrap()
            .unwrap()
            .is_empty()
    );

    let mut canceled = fs.read_dir("/canceled");
    assert!(canceled.as_mut().now_or_never().is_none());
    cx.run_until_parked();
    drop(canceled);
    let mut another = fs.read_dir("/after-cancel");
    assert!(another.as_mut().now_or_never().is_none());
    cx.run_until_parked();
    assert!(another.as_mut().now_or_never().is_none());
    let current = *bridge.requests().last().unwrap();
    bridge.reply(current, cx).unwrap();
    assert!(matches!(another.as_mut().now_or_never(), Some(Ok(list)) if list.is_empty()));
}

#[gpui_kit::test]
fn the_plugin_file_bridge_keeps_individual_deadlines_and_rejects_replies_to_a_closed_tab(
    cx: &mut TestAppContext,
) {
    let bridge = Bridge::new(cx);
    let tab = bridge.open(cx);
    let fs = tab.fs().unwrap();
    let executor = cx.executor();
    let mut first = fs.read_dir("/first");
    assert!(first.as_mut().now_or_never().is_none());
    cx.run_until_parked();
    executor.advance_clock(FILE_TIMEOUT / 2);
    let mut second = fs.read_dir("/second");
    assert!(second.as_mut().now_or_never().is_none());
    cx.run_until_parked();
    executor.advance_clock(FILE_TIMEOUT / 2);
    cx.run_until_parked();
    assert!(first.as_mut().now_or_never().unwrap().is_err());
    assert!(second.as_mut().now_or_never().is_none());
    let requests = bridge.requests();
    assert!(matches!(
        bridge.reply(requests[0], cx),
        Err(HostError::Unavailable)
    ));
    tab.close();
    cx.run_until_parked();
    assert!(second.as_mut().now_or_never().unwrap().is_err());

    let replacement = bridge.open(cx);
    let mut fresh = replacement.fs().unwrap().read_dir("/fresh");
    assert!(fresh.as_mut().now_or_never().is_none());
    cx.run_until_parked();
    assert!(matches!(
        bridge.reply(requests[0], cx),
        Err(HostError::Unavailable)
    ));
    assert!(fresh.as_mut().now_or_never().is_none());
    let current = *bridge.requests().last().unwrap();
    bridge.reply(current, cx).unwrap();
    assert!(fresh.as_mut().now_or_never().unwrap().unwrap().is_empty());
}

#[gpui_kit::test]
fn closing_the_old_file_tab_does_not_clear_requests_from_its_replacement(cx: &mut TestAppContext) {
    let bridge = Bridge::new(cx);
    let (old, hold_lines) = bridge.open_holding_lines(cx);
    let mut retired = old.fs().unwrap().read_dir("/retired");
    assert!(retired.as_mut().now_or_never().is_none());
    cx.run_until_parked();
    old.close();
    cx.run_until_parked();

    let replacement = bridge.open(cx);
    let mut current = replacement.fs().unwrap().read_dir("/current");
    assert!(current.as_mut().now_or_never().is_none());
    cx.run_until_parked();
    let attempts = bridge.requests();
    assert_eq!(attempts.len(), 2);
    assert!(retired.as_mut().now_or_never().unwrap().is_err());
    drop(hold_lines);
    cx.run_until_parked();
    assert!(current.as_mut().now_or_never().is_none());
    bridge.reply(attempts[1], cx).unwrap();
    assert!(matches!(current.as_mut().now_or_never(), Some(Ok(list)) if list.is_empty()));
}

#[gpui_kit::test]
#[ignore = "measure the file bridge's scheduler work with a controlled GPUI clock"]
fn measure_completed_plugin_file_request_timer_work(cx: &mut TestAppContext) {
    use std::{io::Write as _, time::Instant};

    let clock = cx.executor();
    for completed in [32, 512, 4096] {
        let bridge = Bridge::new(cx);
        let tab = bridge.open(cx);
        let fs = tab.fs().unwrap();
        for _ in 0..completed {
            let mut answer = fs.read_dir("/");
            assert!(answer.as_mut().now_or_never().is_none());
            cx.run_until_parked();
            bridge
                .reply(*bridge.requests().last().unwrap(), cx)
                .unwrap();
            assert!(matches!(answer.as_mut().now_or_never(), Some(Ok(list)) if list.is_empty()));
        }

        clock.advance_clock(FILE_TIMEOUT / 2);
        let mut later = fs.read_dir("/later");
        assert!(later.as_mut().now_or_never().is_none());
        cx.run_until_parked();
        let started = Instant::now();
        clock.advance_clock(FILE_TIMEOUT / 2);
        cx.run_until_parked();
        let elapsed = started.elapsed();
        assert!(later.as_mut().now_or_never().is_none());
        clock.advance_clock(FILE_TIMEOUT / 2);
        cx.run_until_parked();
        assert!(later.as_mut().now_or_never().unwrap().is_err());
        tab.close();
        cx.run_until_parked();
        writeln!(
            std::io::stdout().lock(),
            "{completed} answered, processing the first deadline took {} ns",
            elapsed.as_nanos(),
        )
        .unwrap();
    }
}
