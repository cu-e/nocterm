//! Following one host's engine: a listing, then another only of what its events change.

use std::{sync::Arc, time::Duration};

use futures::{
    SinkExt as _, StreamExt as _,
    channel::mpsc,
    future::{Either, select},
    pin_mut,
};
use gpui::{AsyncApp, BackgroundExecutor, WeakEntity};
use nocterm_containers::{Changes, ContainersError, Engine, EventReader};
use nocterm_session::{ExecOutput, HostExec};

use crate::host::{HostContainers, Listed};

/// Delay after a failed listing or repeated short event streams, unless someone asks sooner.
pub const RETRY: Duration = Duration::from_secs(10);
/// How long a burst of events (a Compose project starting) may take before the host is
/// listed once for all of it.
pub const SETTLE: Duration = Duration::from_millis(300);
const POLL_BUDGET: usize = 16;

/// Lists the host and follows its changes, again after failures, until the host has no
/// engine or nobody holds the entity any more.
pub(crate) async fn watch(
    this: WeakEntity<HostContainers>,
    exec: Arc<dyn HostExec>,
    mut engine: Option<Engine>,
    mut asked: mpsc::UnboundedReceiver<Changes>,
    cx: &mut AsyncApp,
) {
    let mut can_reopen_immediately = true;
    loop {
        let (reports, mut listed) = mpsc::channel(0);
        let executor = cx.background_executor().clone();
        let worker_executor = executor.clone();
        let host = exec.clone();
        let worker = executor.spawn(async move {
            let outcome = follow(
                host.as_ref(),
                &mut engine,
                &mut asked,
                &worker_executor,
                reports,
            )
            .await;
            (engine, asked, outcome)
        });
        let mut opened = None;
        while let Some((engine, listing)) = listed.next().await {
            if this
                .update(cx, |this, cx| this.listed(engine, listing, cx))
                .is_err()
            {
                return;
            }
            opened.get_or_insert_with(|| executor.now());
        }
        let outcome;
        (engine, asked, outcome) = worker.await;
        let stream_ended = outcome.is_ok();
        let retry = this.update(cx, |this, cx| this.ended(outcome, cx));
        if !matches!(retry, Ok(true)) {
            return;
        }
        // One immediate catch-up after a break, then wait for a stable stream
        // before granting another. Short-lived subscriptions cannot spin.
        if stream_ended
            && (can_reopen_immediately
                || opened.is_some_and(|start| executor.now().duration_since(start) >= RETRY))
        {
            can_reopen_immediately = false;
            continue;
        }
        let timer = executor.timer(RETRY);
        let request = asked.next();
        pin_mut!(timer, request);
        if let Either::Right((None, _)) = select(timer, request).await {
            return;
        }
    }
}

/// One attempt: a listing, then another of what changed after each burst of events that
/// change something, until the event stream ends.
async fn follow(
    exec: &dyn HostExec,
    engine: &mut Option<Engine>,
    asked: &mut mpsc::UnboundedReceiver<Changes>,
    executor: &BackgroundExecutor,
    mut reports: mpsc::Sender<(Engine, Listed)>,
) -> Result<(), ContainersError> {
    // Only requests preceding this acquisition are covered by its snapshot.
    for _ in 0..POLL_BUDGET {
        if asked.try_recv().is_err() {
            break;
        }
    }
    let (found, snapshot, mut events) = bounded(executor, open(exec, *engine)).await?;
    *engine = Some(found);
    reports
        .send((found, Listed::Both(snapshot)))
        .await
        .map_err(|_| ContainersError::Disconnected)?;
    let mut reader = EventReader::default();
    let mut ready = 0;
    while let Some(changes) = next(&mut events, asked, &mut reader).await {
        if changes.is_empty() {
            cooperate(&mut ready).await;
            continue;
        }
        let mut changes = changes;
        let mut timer = executor.timer(SETTLE);
        loop {
            let event = std::pin::pin!(next(&mut events, asked, &mut reader));
            match select(&mut timer, event).await {
                Either::Left(_) => break,
                Either::Right((Some(more), _)) => changes |= more,
                Either::Right((None, timer)) => {
                    timer.await;
                    break;
                }
            }
            cooperate(&mut ready).await;
        }
        let listed = bounded(executor, relist(found, exec, changes)).await?;
        reports
            .send((found, listed))
            .await
            .map_err(|_| ContainersError::Disconnected)?;
    }
    Ok(())
}

/// A full transport queue can keep every poll ready. Let other workers run.
async fn cooperate(ready: &mut usize) {
    *ready += 1;
    if *ready == POLL_BUDGET {
        *ready = 0;
        let mut yielded = false;
        std::future::poll_fn(|cx| {
            if std::mem::replace(&mut yielded, true) {
                return std::task::Poll::Ready(());
            }
            cx.waker().wake_by_ref();
            std::task::Poll::Pending
        })
        .await;
    }
}

/// Subscribe before acquisition; changes arriving while listing stay in the stream.
async fn open(
    exec: &dyn HostExec,
    known: Option<Engine>,
) -> Result<(Engine, nocterm_containers::Snapshot, ExecOutput), ContainersError> {
    let mut failure = ContainersError::NotInstalled;
    for engine in Engine::ALL
        .into_iter()
        .filter(|engine| known.is_none_or(|known| known == *engine))
    {
        let events = match engine.events(exec).await {
            Ok(events) => events,
            Err(ContainersError::NotInstalled) => continue,
            Err(error) => return Err(error),
        };
        match engine.snapshot(exec).await {
            Ok(snapshot) => return Ok((engine, snapshot, events)),
            Err(error @ (ContainersError::Disconnected | ContainersError::Unsupported)) => {
                return Err(error);
            }
            Err(ContainersError::NotInstalled) => {}
            Err(error) => failure = error,
        }
    }
    Err(failure)
}

/// Decode and collection never occupy the foreground executor; deadline owns cancellation.
async fn bounded<T>(
    executor: &BackgroundExecutor,
    operation: impl std::future::Future<Output = Result<T, ContainersError>>,
) -> Result<T, ContainersError> {
    let timer = executor.timer(Duration::from_secs(30));
    pin_mut!(operation, timer);
    match select(operation, timer).await {
        Either::Left((result, _)) => result,
        Either::Right(_) => Err(ContainersError::TimedOut),
    }
}

async fn next(
    events: &mut ExecOutput,
    asked: &mut mpsc::UnboundedReceiver<Changes>,
    reader: &mut EventReader,
) -> Option<Changes> {
    let output = events.next();
    let request = asked.next();
    pin_mut!(output, request);
    match select(request, output).await {
        Either::Left((changes, _)) => changes,
        Either::Right((chunk, _)) => chunk.map(|chunk| reader.feed(&chunk)),
    }
}

/// Only the listings `changes` names.
async fn relist(
    engine: Engine,
    exec: &dyn HostExec,
    changes: Changes,
) -> Result<Listed, ContainersError> {
    Ok(match (changes.containers(), changes.images()) {
        (true, false) => Listed::Containers(engine.containers(exec).await?),
        (false, true) => Listed::Images(engine.images(exec).await?),
        _ => Listed::Both(engine.snapshot(exec).await?),
    })
}
