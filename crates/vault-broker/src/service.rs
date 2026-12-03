mod fingerprint;
mod fprintd;
mod verify;

#[cfg(test)]
use self::fprintd::FPRINT;
use self::fprintd::FprintdBackend;
use crate::store::{Owner, Store};
use futures::StreamExt as _;
use std::{sync::Arc, time::Duration};
use tokio::sync::{Mutex, watch};
use zbus::{
    Connection,
    fdo::{self, DBusProxy, NameOwnerChangedStream},
    message::Header,
    names::BusName,
    object_server::SignalEmitter,
};
const NAME: &str = "dev.nocterm.VaultBroker1";
const PATH: &str = "/dev/nocterm/VaultBroker1";
struct Broker {
    store: Arc<Mutex<Store>>,
    scanner: Mutex<()>,
    connection: Connection,
    #[cfg(test)]
    fingerprint_uid: u32,
    #[cfg(test)]
    scan_timeout: Duration,
}
/// Progress belongs to one release and is addressed to its original caller.
struct Progress<'a> {
    emitter: SignalEmitter<'a>,
    request: u64,
}

impl Progress<'_> {
    async fn send(&self, remaining: u8) {
        // Bound best-effort delivery so a slow bus cannot stall the scanner.
        let _ = tokio::time::timeout(
            Duration::from_millis(50),
            Broker::release_progress(&self.emitter, self.request, remaining),
        )
        .await;
    }
}

fn denied(error: impl std::fmt::Display) -> fdo::Error {
    fdo::Error::AccessDenied(error.to_string())
}
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "dev.nocterm.VaultBroker1.Error")]
enum LockoutError {
    Locked(String),
}
#[derive(Debug)]
enum ReleaseError {
    Fdo(fdo::Error),
    Locked(LockoutError),
}
impl From<fdo::Error> for ReleaseError {
    fn from(error: fdo::Error) -> Self {
        Self::Fdo(error)
    }
}
impl zbus::DBusError for ReleaseError {
    fn create_reply(&self, header: &Header<'_>) -> zbus::Result<zbus::Message> {
        match self {
            Self::Fdo(error) => error.create_reply(header),
            Self::Locked(error) => error.create_reply(header),
        }
    }
    fn name(&self) -> zbus::names::ErrorName<'_> {
        match self {
            Self::Fdo(error) => error.name(),
            Self::Locked(error) => error.name(),
        }
    }
    fn description(&self) -> Option<&str> {
        match self {
            Self::Fdo(error) => error.description(),
            Self::Locked(error) => error.description(),
        }
    }
}
fn locked() -> ReleaseError {
    ReleaseError::Locked(LockoutError::Locked(
        "Fingerprint unlock is locked after 3 failed attempts. Unlock with the master password."
            .into(),
    ))
}
impl Broker {
    fn fingerprint_uid(&self) -> u32 {
        #[cfg(test)]
        {
            self.fingerprint_uid
        }
        #[cfg(not(test))]
        {
            0
        }
    }
    async fn owner(&self, header: &Header<'_>) -> fdo::Result<Owner> {
        let sender = header.sender().ok_or_else(|| denied("Missing sender"))?;
        let dbus = DBusProxy::new(&self.connection).await.map_err(denied)?;
        let uid = dbus
            .get_connection_unix_user(BusName::from(sender.clone()))
            .await
            .map_err(denied)?;
        if uid == 0 {
            return Err(denied("Vault registrations require a desktop user"));
        }
        Ok(Owner {
            uid,
            connection: sender.to_string(),
        })
    }
    fn scan_timeout(&self) -> Duration {
        #[cfg(test)]
        {
            self.scan_timeout
        }
        #[cfg(not(test))]
        {
            Duration::from_secs(30)
        }
    }
    async fn verify(
        &self,
        owner: &Owner,
        binding: &str,
        token: &str,
        cancel: &watch::Receiver<bool>,
        progress: Option<&Progress<'_>>,
    ) -> fdo::Result<()> {
        let backend = FprintdBackend::new(&self.connection, self.fingerprint_uid()).await?;
        let request = verify::Request {
            attempts: verify::Attempts {
                store: &self.store,
                owner,
                binding,
                token,
            },
            scanner: &self.scanner,
            cancel,
            scan_timeout: self.scan_timeout(),
            progress,
        };
        verify::verify(&backend, &request).await
    }

    async fn verify_connected(
        &self,
        owner: &Owner,
        binding: &str,
        token: &str,
        cancel: &watch::Receiver<bool>,
        progress: Option<&Progress<'_>>,
        remaining: u8,
    ) -> fdo::Result<()> {
        // The observer sees losses after admission. This one check covers a
        // loss processed between reading the caller's credentials and admission.
        let dbus = DBusProxy::new(&self.connection).await.map_err(denied)?;
        let name = BusName::try_from(owner.connection.as_str()).map_err(denied)?;
        if !dbus.name_has_owner(name).await.map_err(denied)? {
            return Err(denied("Client disconnected"));
        }
        if let Some(progress) = progress {
            progress.send(remaining).await;
        }
        self.verify(owner, binding, token, cancel, progress).await
    }

    async fn release_key(
        &self,
        owner: Owner,
        binding: &str,
        token: &str,
        progress: Option<&Progress<'_>>,
    ) -> Result<Vec<u8>, ReleaseError> {
        let (cancel, remaining) = {
            let mut store = self.store.lock().await;
            let entry = store.entry(&owner, binding, token).map_err(denied)?;
            if entry.attempts_remaining == 0 {
                return Err(locked());
            }
            let cancelled = entry
                .start_release(&owner)
                .ok_or_else(|| denied("Authentication is already in progress"))?;
            (cancelled, entry.attempts_remaining)
        };
        let result = self
            .verify_connected(&owner, binding, token, &cancel, progress, remaining)
            .await;
        let mut store = self.store.lock().await;
        let entry = store.entry(&owner, binding, token).map_err(denied)?;
        entry.finish_release();
        if result.is_err() && entry.attempts_remaining == 0 {
            return Err(locked());
        }
        result?;
        if *cancel.borrow() {
            return Err(denied("Authentication cancelled").into());
        }
        entry.touched = std::time::Instant::now();
        Ok(entry.key.to_vec())
    }
}
#[zbus::interface(name = "dev.nocterm.VaultBroker1")]
impl Broker {
    async fn enroll(
        &self,
        binding: String,
        key: Vec<u8>,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<String> {
        let key = zeroize::Zeroizing::new(key);
        if key.len() != 32 {
            return Err(denied("Invalid key length"));
        }
        let owner = self.owner(&header).await?;
        let mut secret = zeroize::Zeroizing::new([0; 32]);
        secret.copy_from_slice(&key);
        self.store
            .lock()
            .await
            .enroll(owner, binding, secret)
            .map_err(denied)
    }
    async fn registered(
        &self,
        binding: String,
        token: String,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<bool> {
        let owner = self.owner(&header).await?;
        Ok(self
            .store
            .lock()
            .await
            .entry(&owner, &binding, &token)
            .is_ok())
    }
    async fn attempts_remaining(
        &self,
        binding: String,
        token: String,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<u8> {
        let owner = self.owner(&header).await?;
        Ok(self
            .store
            .lock()
            .await
            .entry(&owner, &binding, &token)
            .map_err(denied)?
            .attempts_remaining)
    }
    async fn release(
        &self,
        binding: String,
        token: String,
        #[zbus(header)] header: Header<'_>,
    ) -> Result<Vec<u8>, ReleaseError> {
        let owner = self.owner(&header).await?;
        self.release_key(owner, &binding, &token, None).await
    }

    async fn release_with_progress(
        &self,
        binding: String,
        token: String,
        request: u64,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<Vec<u8>, ReleaseError> {
        let owner = self.owner(&header).await?;
        let sender = header.sender().ok_or_else(|| denied("Missing sender"))?;
        let progress = Progress {
            emitter: emitter.set_destination(BusName::from(sender.clone())),
            request,
        };
        self.release_key(owner, &binding, &token, Some(&progress))
            .await
    }

    #[zbus(signal)]
    async fn release_progress(
        emitter: &SignalEmitter<'_>,
        request: u64,
        remaining: u8,
    ) -> zbus::Result<()>;

    async fn cancel(
        &self,
        binding: String,
        token: String,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        let owner = self.owner(&header).await?;
        self.store
            .lock()
            .await
            .entry(&owner, &binding, &token)
            .map_err(denied)?
            .cancel_release();
        Ok(())
    }
    async fn remove(
        &self,
        binding: String,
        token: String,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        let owner = self.owner(&header).await?;
        self.store
            .lock()
            .await
            .remove(&owner, &binding, &token)
            .map_err(denied)
    }
}
pub(crate) async fn run() -> Result<(), Box<dyn std::error::Error>> {
    if nix::unistd::getuid().as_raw() != 0 {
        return Err("Install the root-owned vault broker service; do not run the desktop application as root".into());
    }
    let connection = zbus::connection::Builder::address("unix:path=/run/dbus/system_bus_socket")?
        .method_timeout(Duration::from_secs(5))
        .build()
        .await?;
    let changes = connection_losses(&connection).await?;
    let store = Arc::new(Mutex::new(Store::default()));
    connection
        .object_server()
        .at(
            PATH,
            Broker {
                store: store.clone(),
                scanner: Mutex::new(()),
                connection: connection.clone(),
                #[cfg(test)]
                fingerprint_uid: 0,
                #[cfg(test)]
                scan_timeout: Duration::from_secs(30),
            },
        )
        .await?;
    connection.request_name(NAME).await?;
    observe_connections(changes, store, Duration::from_secs(30)).await
}

async fn connection_losses(connection: &Connection) -> zbus::Result<NameOwnerChangedStream> {
    let dbus = DBusProxy::new(connection).await?;
    dbus.receive_name_owner_changed_with_args(&[(2, "")]).await
}

async fn observe_connections(
    mut changes: NameOwnerChangedStream,
    store: Arc<Mutex<Store>>,
    expiry_period: Duration,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut expiry = tokio::time::interval(expiry_period);
    expiry.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            change = changes.next() => {
                let Some(change) = change else { break; };
                let args = change.args()?;
                if let BusName::Unique(name) = args.name() {
                    store.lock().await.disconnected(name.as_str());
                }
            }
            _ = expiry.tick() => store.lock().await.expire(),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
