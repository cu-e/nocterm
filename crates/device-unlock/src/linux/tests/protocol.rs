use super::*;
use std::{
    io::{BufRead as _, BufReader},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
};
struct Bus {
    child: Child,
    address: String,
}
impl Bus {
    fn new() -> Self {
        let mut child = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut address = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        Self {
            child,
            address: address.trim().into(),
        }
    }
    async fn connect(&self) -> Connection {
        zbus::connection::Builder::address(self.address.as_str())
            .unwrap()
            .build()
            .await
            .unwrap()
    }
}
impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
struct FaultingBroker {
    started: Arc<AtomicBool>,
    cancelled: Arc<AtomicBool>,
}
#[zbus::interface(name = "dev.nocterm.VaultBroker1")]
impl FaultingBroker {
    fn attempts_remaining(&self, _binding: &str, _token: &str) -> zbus::fdo::Result<u8> {
        if self.started.load(Ordering::SeqCst) {
            Err(zbus::fdo::Error::AccessDenied("progress denied".into()))
        } else {
            Ok(3)
        }
    }
    async fn release(&self, _binding: &str, _token: &str) -> zbus::fdo::Result<Vec<u8>> {
        self.started.store(true, Ordering::SeqCst);
        while !self.cancelled.load(Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        Err(zbus::fdo::Error::AccessDenied("cancelled".into()))
    }
    fn cancel(&self, _binding: &str, _token: &str) {
        self.cancelled.store(true, Ordering::SeqCst);
    }
}
struct OldBroker;
#[zbus::interface(name = "dev.nocterm.VaultBroker1")]
impl OldBroker {
    fn release(&self, _binding: &str, _token: &str) -> Vec<u8> {
        vec![42; 32]
    }
}
struct CancelledBroker;
#[zbus::interface(name = "dev.nocterm.VaultBroker1")]
impl CancelledBroker {
    fn attempts_remaining(&self, _binding: &str, _token: &str) -> u8 {
        2
    }
    async fn release(&self, _binding: &str, _token: &str) -> zbus::fdo::Result<Vec<u8>> {
        tokio::time::sleep(Duration::from_millis(100)).await;
        Err(zbus::fdo::Error::AccessDenied(
            "Authentication cancelled".into(),
        ))
    }
}
#[tokio::test]
async fn failed_progress_request_cancels_inflight_broker_authentication() {
    let bus = Bus::new();
    let service = bus.connect().await;
    let client = bus.connect().await;
    let started = Arc::new(AtomicBool::new(false));
    let cancelled = Arc::new(AtomicBool::new(false));
    service
        .object_server()
        .at(
            PATH,
            FaultingBroker {
                started: started.clone(),
                cancelled: cancelled.clone(),
            },
        )
        .await
        .unwrap();
    service.request_name(BROKER).await.unwrap();
    let proxy = Proxy::new(&client, BROKER, PATH, BROKER).await.unwrap();
    let result = tokio::time::timeout(
        Duration::from_secs(3),
        release_key(&proxy, &("binding", "token"), &DeviceCancellation::never()),
    )
    .await
    .unwrap();
    assert!(matches!(result,Err(E::Platform(error)) if error == "progress denied"));
    assert!(started.load(Ordering::SeqCst));
    assert!(cancelled.load(Ordering::SeqCst));
}
#[tokio::test]
async fn old_broker_without_progress_still_releases_authenticated_key() {
    let bus = Bus::new();
    let service = bus.connect().await;
    let client = bus.connect().await;
    service.object_server().at(PATH, OldBroker).await.unwrap();
    service.request_name(BROKER).await.unwrap();
    let proxy = Proxy::new(&client, BROKER, PATH, BROKER).await.unwrap();
    let key = release_key(&proxy, &("binding", "token"), &DeviceCancellation::never())
        .await
        .unwrap();
    assert_eq!(*key, [42; 32]);
}

#[tokio::test]
async fn remote_cancel_terminates_release_while_progress_is_still_available() {
    let bus = Bus::new();
    let service = bus.connect().await;
    let client = bus.connect().await;
    service
        .object_server()
        .at(PATH, CancelledBroker)
        .await
        .unwrap();
    service.request_name(BROKER).await.unwrap();
    let proxy = Proxy::new(&client, BROKER, PATH, BROKER).await.unwrap();
    let result = tokio::time::timeout(
        Duration::from_secs(3),
        release_key(&proxy, &("binding", "token"), &DeviceCancellation::never()),
    )
    .await
    .expect("a remote cancellation must not leave the client polling indefinitely");
    assert!(matches!(result, Err(E::Platform(error)) if error == "Authentication cancelled"));
}

struct SignalBroker {
    cancel: Option<Arc<AtomicBool>>,
    polls: Arc<AtomicUsize>,
    wait: Duration,
}

#[zbus::interface(name = "dev.nocterm.VaultBroker1")]
impl SignalBroker {
    fn attempts_remaining(&self, _binding: &str, _token: &str) -> u8 {
        self.polls.fetch_add(1, Ordering::Relaxed);
        3
    }

    async fn release_with_progress(
        &self,
        _binding: &str,
        _token: &str,
        request: u64,
        #[zbus(signal_emitter)] emitter: zbus::object_server::SignalEmitter<'_>,
    ) -> zbus::fdo::Result<Vec<u8>> {
        for (id, count) in [(request, 3), (request.wrapping_add(1), 0)] {
            Self::release_progress(&emitter, id, count)
                .await
                .map_err(zbus::fdo::Error::from)?;
        }
        if let Some(cancel) = &self.cancel {
            while !cancel.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            return Err(zbus::fdo::Error::AccessDenied("cancelled".into()));
        }
        tokio::time::sleep(self.wait).await;
        Self::release_progress(&emitter, request, 2)
            .await
            .map_err(zbus::fdo::Error::from)?;
        Ok(vec![42; 32])
    }

    fn cancel(&self, _binding: &str, _token: &str) {
        if let Some(cancel) = &self.cancel {
            cancel.store(true, Ordering::SeqCst);
        }
    }

    #[zbus(signal)]
    async fn release_progress(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        request: u64,
        remaining: u8,
    ) -> zbus::Result<()>;
}

async fn signal_broker(bus: &Bus, broker: SignalBroker) -> (Connection, Connection) {
    let service = bus.connect().await;
    let client = bus.connect().await;
    service.object_server().at(PATH, broker).await.unwrap();
    service.request_name(BROKER).await.unwrap();
    (service, client)
}

#[tokio::test]
async fn progress_is_read_from_the_matching_operation_without_polling() {
    let bus = Bus::new();
    let polls = Arc::new(AtomicUsize::new(0));
    let (service, client) = signal_broker(
        &bus,
        SignalBroker {
            cancel: None,
            polls: polls.clone(),
            wait: Duration::from_millis(150),
        },
    )
    .await;
    let proxy = Proxy::new(
        &client,
        service.unique_name().unwrap().to_owned(),
        PATH,
        BROKER,
    )
    .await
    .unwrap();
    let reports = Arc::new(std::sync::Mutex::new(Vec::new()));
    let read = reports.clone();
    let cancel = DeviceCancellation::never().with_progress(Arc::new(move |value| {
        read.lock().unwrap().push(value);
    }));
    let result = tokio::time::timeout(
        Duration::from_secs(3),
        release_key(&proxy, &("binding", "token"), &cancel),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(*result, [42; 32]);
    assert_eq!(*reports.lock().unwrap(), [3, 2]);
    assert_eq!(polls.load(Ordering::Relaxed), 0);
}

#[tokio::test]
async fn cancelling_signal_based_release_sends_cancel_without_falling_back() {
    let bus = Bus::new();
    let polls = Arc::new(AtomicUsize::new(0));
    let done = Arc::new(AtomicBool::new(false));
    let (_service, client) = signal_broker(
        &bus,
        SignalBroker {
            cancel: Some(done.clone()),
            polls: polls.clone(),
            wait: Duration::ZERO,
        },
    )
    .await;
    let proxy = Proxy::new(&client, BROKER, PATH, BROKER).await.unwrap();
    let epoch = Arc::new(AtomicU64::new(0));
    let cancel =
        DeviceCancellation::for_epoch(epoch.clone(), 0).with_progress(Arc::new(move |_| {
            epoch.fetch_add(1, Ordering::SeqCst);
        }));
    let result = tokio::time::timeout(
        Duration::from_secs(2),
        release_key(&proxy, &("binding", "token"), &cancel),
    )
    .await
    .unwrap();
    assert!(matches!(result, Err(E::Cancelled)));
    assert!(done.load(Ordering::SeqCst));
    assert_eq!(polls.load(Ordering::Relaxed), 0);
}
