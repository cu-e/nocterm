use crate::VaultService;
use futures::{
    executor::block_on,
    task::{ArcWake, waker},
};
use nocterm_session::Secret;
use nocterm_vault::{VaultError, VaultStatus};
use std::task::{Context, Poll};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

const MASTER: &str = "test unique master passphrase";

#[derive(Default)]
struct Woken(AtomicBool);
impl ArcWake for Woken {
    fn wake_by_ref(this: &Arc<Self>) {
        this.0.store(true, Ordering::SeqCst);
    }
}

struct Signal(mpsc::SyncSender<()>);

impl ArcWake for Signal {
    fn wake_by_ref(this: &Arc<Self>) {
        let _ = this.0.try_send(());
    }
}

fn locked_vault(directory: &tempfile::TempDir) -> VaultService {
    let service =
        VaultService::new(directory.path().join("vault"), Duration::from_secs(60)).unwrap();
    block_on(service.create(Secret::new(MASTER))).unwrap();
    service.lock();
    service
}

#[test]
fn unlocking_on_the_worker_wakes_a_waiter_without_a_timer() {
    let directory = tempfile::tempdir().unwrap();
    let service = locked_vault(&directory);
    assert_eq!(service.status(), VaultStatus::Locked);
    let woken = Arc::new(Woken::default());
    let waker = waker(woken.clone());
    let mut cx = Context::from_waker(&waker);
    let mut waiting = service.wait_unlocked();
    assert!(waiting.as_mut().poll(&mut cx).is_pending());

    block_on(service.unlock(Secret::new(MASTER))).unwrap();
    assert!(woken.0.load(Ordering::SeqCst), "unlocking wakes the waiter");
    assert_eq!(waiting.as_mut().poll(&mut cx), Poll::Ready(()));
    assert_eq!(service.status(), VaultStatus::Unlocked);
}

#[test]
fn locking_publishes_a_change() {
    let directory = tempfile::tempdir().unwrap();
    let service = locked_vault(&directory);
    block_on(service.unlock(Secret::new(MASTER))).unwrap();
    let seen = service.revision();
    let woken = Arc::new(Woken::default());
    let waker = waker(woken.clone());
    let mut cx = Context::from_waker(&waker);
    let mut changed = service.changed(seen);
    assert!(changed.as_mut().poll(&mut cx).is_pending());

    service.lock();
    assert!(woken.0.load(Ordering::SeqCst));
    assert!(matches!(changed.as_mut().poll(&mut cx), Poll::Ready(now) if now != seen));
    assert_eq!(service.status(), VaultStatus::Locked);
}

#[test]
fn changing_the_timeout_reapplies_it_to_idle_time_without_new_vault_activity() {
    let directory = tempfile::tempdir().unwrap();
    let service =
        VaultService::new(directory.path().join("vault"), Duration::from_secs(1)).unwrap();
    block_on(service.create(Secret::new(MASTER))).unwrap();
    let mut changed = service.changed(service.revision());
    let (sender, receiver) = mpsc::sync_channel(1);
    let waker = waker(Arc::new(Signal(sender)));
    let mut cx = Context::from_waker(&waker);
    assert!(changed.as_mut().poll(&mut cx).is_pending());

    service.set_auto_lock(Duration::from_secs(60));
    assert_eq!(
        receiver.recv_timeout(Duration::from_millis(1350)),
        Err(mpsc::RecvTimeoutError::Timeout)
    );
    assert_eq!(service.status(), VaultStatus::Unlocked);

    service.set_auto_lock(Duration::from_secs(1));
    receiver.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(changed.as_mut().poll(&mut cx).is_ready());
    assert_eq!(service.status(), VaultStatus::Locked);
    assert!(matches!(block_on(service.list()), Err(VaultError::Locked)));
}

#[test]
fn a_missing_vault_reports_missing() {
    let directory = tempfile::tempdir().unwrap();
    let service =
        VaultService::new(directory.path().join("vault"), Duration::from_secs(60)).unwrap();
    assert_eq!(service.status(), VaultStatus::Missing);
}

#[test]
fn management_can_reveal_an_unbound_password_only_while_unlocked() {
    let directory = tempfile::tempdir().unwrap();
    let service = locked_vault(&directory);
    block_on(service.unlock(Secret::new(MASTER))).unwrap();
    let id = block_on(service.put(
        None,
        "named password".into(),
        nocterm_vault::CredentialBinding::password([]),
        Secret::new("synthetic password"),
    ))
    .unwrap();
    assert_eq!(
        block_on(service.reveal_password(id)).unwrap().expose(),
        "synthetic password"
    );
    service.lock();
    assert!(matches!(
        block_on(service.reveal_password(id)),
        Err(VaultError::Locked | VaultError::Cancelled)
    ));
}
