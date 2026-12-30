//! Windows Hello's private RSA key is required to unwrap the vault KEK.
use crate::platform;
use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{Aead as _, KeyInit as _, Payload},
};
use nocterm_vault::{
    DeviceAvailability, DeviceCancellation, DeviceCapability, DeviceUnlockError as E,
    DeviceUnlockProvider, VaultBinding, VaultKey,
};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use windows::{
    Security::{
        Credentials::{
            KeyCredential, KeyCredentialCreationOption, KeyCredentialManager, KeyCredentialStatus,
        },
        Cryptography::CryptographicBuffer,
    },
    core::{HRESULT, HSTRING},
};
use windows_future::{AsyncStatus, IAsyncOperation};
use zeroize::{Zeroize as _, Zeroizing};

const HELLO_TIMEOUT: Duration = Duration::from_secs(30);
const WINBIO_E_INVALID_TICKET: HRESULT = HRESULT(0x8009_8044_u32 as i32);

enum RequestError {
    Cancelled,
    TimedOut,
    RejectedTicket(windows::core::Error),
    Windows(windows::core::Error),
}

impl RequestError {
    fn finished(error: windows::core::Error) -> Self {
        if error.code() == WINBIO_E_INVALID_TICKET {
            Self::RejectedTicket(error)
        } else {
            Self::Windows(error)
        }
    }
}

impl From<RequestError> for E {
    fn from(error: RequestError) -> Self {
        match error {
            RequestError::Cancelled => Self::Cancelled,
            RequestError::TimedOut => Self::Platform(
                "Windows Hello timed out. Try again or use your master password.".into(),
            ),
            RequestError::RejectedTicket(error) | RequestError::Windows(error) => platform(error),
        }
    }
}

fn operation<T: windows::core::RuntimeType>(
    operation: &IAsyncOperation<T>,
    cancel: &DeviceCancellation,
    deadline: Instant,
) -> Result<T, RequestError> {
    while operation.Status().map_err(RequestError::Windows)? == AsyncStatus::Started {
        if cancel.is_cancelled() || Instant::now() >= deadline {
            let _ = operation.Cancel();
            return Err(if cancel.is_cancelled() {
                RequestError::Cancelled
            } else {
                RequestError::TimedOut
            });
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if cancel.is_cancelled() {
        return Err(RequestError::Cancelled);
    }
    if Instant::now() >= deadline {
        return Err(RequestError::TimedOut);
    }
    operation.GetResults().map_err(RequestError::finished)
}

// Cancel is advisory. WinRT may have completed just before cancellation
// or may still deliver a successful creation after the caller has returned.
fn prompt_result<T: windows::core::RuntimeType + 'static>(
    op: IAsyncOperation<T>,
    cancel: &DeviceCancellation,
    deadline: Instant,
    discard: impl FnOnce(T) + Send + 'static,
) -> Result<T, RequestError> {
    let result = operation(&op, cancel, deadline);
    if matches!(
        result,
        Err(RequestError::Cancelled | RequestError::TimedOut)
    ) {
        op.when(move |late| {
            if let Ok(value) = late {
                discard(value);
            }
        })
        .map_err(RequestError::Windows)?;
    }
    result
}

const MAX_ATTEMPTS: u8 = 3;

// Enrollment creates a credential and then signs with it. Both steps share
// the same rejection limit and deadline for this user action.
struct HelloSession<'a> {
    cancel: &'a DeviceCancellation,
    deadline: Instant,
    rejected: u8,
}

impl<'a> HelloSession<'a> {
    fn new(cancel: &'a DeviceCancellation) -> Self {
        Self {
            cancel,
            deadline: Instant::now() + HELLO_TIMEOUT,
            rejected: 0,
        }
    }

    fn prompt<T: windows::core::RuntimeType + 'static>(
        &mut self,
        action: &str,
        start: impl FnMut() -> windows::core::Result<IAsyncOperation<T>>,
    ) -> Result<T, E> {
        self.prompt_with_cleanup(action, start, |_| {})
    }

    fn prompt_with_cleanup<T: windows::core::RuntimeType + 'static>(
        &mut self,
        action: &str,
        mut start: impl FnMut() -> windows::core::Result<IAsyncOperation<T>>,
        discard: impl FnOnce(T) + Clone + Send + 'static,
    ) -> Result<T, E> {
        loop {
            self.cancel.check()?;
            if Instant::now() >= self.deadline {
                return Err(RequestError::TimedOut.into());
            }
            let result = start()
                .map_err(RequestError::finished)
                .and_then(|op| prompt_result(op, self.cancel, self.deadline, discard.clone()));
            // Transfer a successful creation directly into enrollment's
            // cleanup scope before observing cancellation again.
            let error = match result {
                Ok(value) => return Ok(value),
                Err(error) => error,
            };
            self.cancel.check()?;
            match error {
                RequestError::RejectedTicket(error) => {
                    self.rejected += 1;
                    if self.rejected >= MAX_ATTEMPTS {
                        return Err(E::Platform(format!(
                            "Windows Hello could not verify your face or fingerprint after {MAX_ATTEMPTS} attempts. \
                             Try again and choose PIN in Windows Security, or use your master password. ({})",
                            error.code()
                        )));
                    }
                }
                RequestError::Windows(error) => {
                    return Err(E::Platform(format!(
                        "Windows Hello failed while {action}: {error}"
                    )));
                }
                error => return Err(error.into()),
            }
        }
    }
}
pub(super) struct Windows;
fn delete_credential(name: &HSTRING) -> Result<(), E> {
    let operation = KeyCredentialManager::DeleteAsync(name).map_err(platform)?;
    let started = std::time::Instant::now();
    while operation.Status().map_err(platform)? == AsyncStatus::Started {
        if started.elapsed() > std::time::Duration::from_secs(5) {
            let _ = operation.Cancel();
            return Err(E::Platform("Windows Hello cleanup timed out".into()));
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    operation.GetResults().map_err(platform)
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Token {
    version: u8,
    nonce: [u8; 32],
    wrap_nonce: [u8; 24],
    wrapped: Vec<u8>,
}
fn name(binding: VaultBinding, nonce: &[u8; 32]) -> HSTRING {
    let suffix = nonce.iter().map(|b| format!("{b:02x}")).collect::<String>();
    format!(
        "dev.nocterm.Nocterm.device-unlock.v1.{}.{}",
        binding.identifier(),
        suffix
    )
    .into()
}
fn token(bytes: &[u8]) -> Result<Token, E> {
    if bytes.len() > 4096 {
        return Err(E::Invalidated);
    }
    let token: Token = serde_json::from_slice(bytes).map_err(|_| E::Invalidated)?;
    if token.version != 1 || token.wrapped.len() != 48 {
        return Err(E::Invalidated);
    }
    Ok(token)
}
fn challenge(binding: VaultBinding, nonce: &[u8; 32]) -> Vec<u8> {
    let mut bytes = b"dev.nocterm.Nocterm/hello-key-wrap/v1\0".to_vec();
    bytes.extend_from_slice(&binding.vault_id);
    bytes.extend_from_slice(&binding.salt);
    bytes.extend_from_slice(nonce);
    bytes
}
fn signed_key(
    credential: &KeyCredential,
    binding: VaultBinding,
    nonce: &[u8; 32],
    session: &mut HelloSession<'_>,
) -> Result<VaultKey, E> {
    let cancel = session.cancel;
    cancel.check()?;
    let input =
        CryptographicBuffer::CreateFromByteArray(&challenge(binding, nonce)).map_err(platform)?;
    let result = session.prompt("signing with the vault credential", || {
        credential.RequestSignAsync(&input)
    })?;
    match result.Status().map_err(platform)? {
        KeyCredentialStatus::Success => {}
        KeyCredentialStatus::UserCanceled | KeyCredentialStatus::UserPrefersPassword => {
            return Err(E::Cancelled);
        }
        KeyCredentialStatus::NotFound => return Err(E::Invalidated),
        _ => return Err(E::Authentication),
    }
    cancel.check()?;
    let mut bytes = windows::core::Array::new();
    CryptographicBuffer::CopyToByteArray(&result.Result().map_err(platform)?, &mut bytes)
        .map_err(platform)?;
    let signature = Zeroizing::new(bytes.as_slice().to_vec());
    bytes[..].zeroize();
    if signature.len() != 256 {
        return Err(E::Invalidated);
    }
    let mut key = VaultKey::new([0; 32]);
    hkdf::Hkdf::<sha2::Sha256>::new(Some(nonce), &signature)
        .expand(b"nocterm/vault/hello-wrapping/v1", key.as_mut())
        .map_err(|_| E::Authentication)?;
    Ok(key)
}
impl DeviceUnlockProvider for Windows {
    fn probe(&self) -> Result<DeviceCapability, E> {
        let available = KeyCredentialManager::IsSupportedAsync()
            .ok()
            .and_then(|op| {
                operation(
                    &op,
                    &DeviceCancellation::never(),
                    Instant::now() + HELLO_TIMEOUT,
                )
                .ok()
            })
            .unwrap_or(false);
        Ok(DeviceCapability {
            availability: if available {
                DeviceAvailability::Available
            } else {
                DeviceAvailability::NotEnrolled
            },
            label: "Windows Hello".into(),
            detail: if available {
                "Windows Hello protects this device's unlock key. Windows chooses fingerprint, face or PIN; fingerprint-only authentication cannot be enforced."
            } else {
                "Set up Windows Hello in your system settings, or use the master password."
            }
            .into(),
            enabled: false,
            armed: false,
            session_only: false,
        })
    }
    fn enroll(
        &self,
        binding: VaultBinding,
        key: VaultKey,
        cancel: &DeviceCancellation,
    ) -> Result<Vec<u8>, E> {
        cancel.check()?;
        let mut nonce = [0; 32];
        let mut wrap_nonce = [0; 24];
        getrandom::fill(&mut nonce).map_err(platform)?;
        getrandom::fill(&mut wrap_nonce).map_err(platform)?;
        let key_name = name(binding, &nonce);
        let mut session = HelloSession::new(cancel);
        let abandoned = key_name.clone();
        let result = session.prompt_with_cleanup(
            "creating the vault credential",
            || {
                KeyCredentialManager::RequestCreateAsync(
                    &key_name,
                    KeyCredentialCreationOption::FailIfExists,
                )
            },
            move |result| {
                if result
                    .Status()
                    .is_ok_and(|status| status == KeyCredentialStatus::Success)
                {
                    let _ = delete_credential(&abandoned);
                }
            },
        )?;
        match result.Status().map_err(platform)? {
            KeyCredentialStatus::Success => {}
            KeyCredentialStatus::UserCanceled | KeyCredentialStatus::UserPrefersPassword => {
                return Err(E::Cancelled);
            }
            _ => return Err(E::Authentication),
        }
        let enrollment = (|| {
            let credential = result.Credential().map_err(platform)?;
            let wrapping = signed_key(&credential, binding, &nonce, &mut session)?;
            let cipher = XChaCha20Poly1305::new_from_slice(wrapping.as_slice())
                .map_err(|_| E::Authentication)?;
            let aad = challenge(binding, &nonce);
            let wrapped = cipher
                .encrypt(
                    &XNonce::from(wrap_nonce),
                    Payload {
                        msg: key.as_slice(),
                        aad: &aad,
                    },
                )
                .map_err(|_| E::Authentication)?;
            cancel.check()?;
            serde_json::to_vec(&Token {
                version: 1,
                nonce,
                wrap_nonce,
                wrapped,
            })
            .map_err(platform)
        })();
        if enrollment.is_err() {
            let _ = delete_credential(&key_name);
        }
        enrollment
    }
    fn release(
        &self,
        binding: VaultBinding,
        bytes: &[u8],
        cancel: &DeviceCancellation,
    ) -> Result<VaultKey, E> {
        cancel.check()?;
        let token = token(bytes)?;
        let mut session = HelloSession::new(cancel);
        let result = operation(
            &KeyCredentialManager::OpenAsync(&name(binding, &token.nonce)).map_err(platform)?,
            cancel,
            session.deadline,
        )?;
        if result.Status().map_err(platform)? != KeyCredentialStatus::Success {
            return Err(E::Invalidated);
        }
        let wrapping = signed_key(
            &result.Credential().map_err(platform)?,
            binding,
            &token.nonce,
            &mut session,
        )?;
        let cipher = XChaCha20Poly1305::new_from_slice(wrapping.as_slice())
            .map_err(|_| E::Authentication)?;
        let aad = challenge(binding, &token.nonce);
        let bytes = Zeroizing::new(
            cipher
                .decrypt(
                    &XNonce::from(token.wrap_nonce),
                    Payload {
                        msg: &token.wrapped,
                        aad: &aad,
                    },
                )
                .map_err(|_| E::Authentication)?,
        );
        cancel.check()?;
        if bytes.len() != 32 {
            return Err(E::Invalidated);
        }
        let mut key = VaultKey::new([0; 32]);
        key.copy_from_slice(&bytes);
        Ok(key)
    }
    fn remove(&self, binding: VaultBinding, bytes: &[u8]) -> Result<(), E> {
        let token = token(bytes)?;
        delete_credential(&name(binding, &token.nonce))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    };

    #[test]
    fn the_third_hello_attempt_can_succeed() {
        let mut results = [
            Err(windows::core::Error::from_hresult(WINBIO_E_INVALID_TICKET)),
            Err(windows::core::Error::from_hresult(WINBIO_E_INVALID_TICKET)),
            Ok(true),
        ]
        .into_iter();
        let accepted = HelloSession::new(&DeviceCancellation::never()).prompt("signing", || {
            Ok(IAsyncOperation::ready(results.next().unwrap()))
        });
        assert!(accepted.unwrap());
    }

    #[test]
    fn three_rejected_biometric_tickets_offer_pin_fallback() {
        let mut results = std::array::from_fn::<_, 3, _>(|_| {
            IAsyncOperation::<bool>::ready(Err(windows::core::Error::from_hresult(
                WINBIO_E_INVALID_TICKET,
            )))
        })
        .into_iter();
        let error = HelloSession::new(&DeviceCancellation::never())
            .prompt("creating the vault credential", || {
                Ok(results.next().unwrap())
            })
            .unwrap_err()
            .to_string();
        assert!(error.contains("after 3 attempts"));
        assert!(error.contains("0x80098044"));
        assert!(error.contains("choose PIN"));
    }

    #[test]
    fn enrollment_and_signing_share_the_rejection_limit() {
        let cancel = DeviceCancellation::never();
        let mut session = HelloSession::new(&cancel);
        let rejected = || windows::core::Error::from_hresult(WINBIO_E_INVALID_TICKET);
        let mut creation = [Err(rejected()), Ok(true)].into_iter();
        session
            .prompt("creating", || {
                Ok(IAsyncOperation::ready(creation.next().unwrap()))
            })
            .unwrap();
        let mut signing = [Err(rejected()), Err(rejected()), Ok(true)].into_iter();
        let error = session
            .prompt("signing", || {
                Ok(IAsyncOperation::ready(signing.next().unwrap()))
            })
            .unwrap_err();
        assert!(error.to_string().contains("after 3 attempts"));
    }

    #[test]
    fn expired_creation_discards_a_credential_completed_after_timeout() {
        let (finish, pending) = std::sync::mpsc::channel();
        let (send, receive) = std::sync::mpsc::channel();
        // WinRT cancellation is advisory. Complete only after the caller
        // has given up and dropped its handle to the operation.
        let op = IAsyncOperation::spawn(move || Ok(pending.recv().unwrap_or(false)));
        let result = prompt_result(
            op,
            &DeviceCancellation::never(),
            Instant::now(),
            move |credential| {
                let _ = send.send(credential);
            },
        );
        assert!(matches!(result, Err(RequestError::TimedOut)));
        finish.send(true).unwrap();
        assert!(receive.recv_timeout(Duration::from_secs(5)).unwrap());
    }

    #[test]
    fn cancelled_creation_discards_an_already_completed_credential() {
        let epoch = Arc::new(AtomicU64::new(0));
        let cancel = DeviceCancellation::for_epoch(epoch.clone(), 0);
        let (send, receive) = std::sync::mpsc::channel();
        let result = HelloSession::new(&cancel).prompt_with_cleanup(
            "creating",
            || {
                let ready = IAsyncOperation::ready(Ok(true));
                epoch.store(1, Ordering::SeqCst);
                Ok(ready)
            },
            move |credential| {
                let _ = send.send(credential);
            },
        );
        assert!(matches!(result, Err(E::Cancelled)));
        assert!(receive.recv_timeout(Duration::from_secs(2)).unwrap());
    }

    #[test]
    fn cancelled_hello_request_cannot_open_another_prompt() {
        let epoch = Arc::new(AtomicU64::new(0));
        let cancel = DeviceCancellation::for_epoch(epoch.clone(), 0);
        let mut results = [windows::core::Error::from_hresult(WINBIO_E_INVALID_TICKET)].into_iter();
        let result = HelloSession::new(&cancel).prompt::<bool>("signing", || {
            epoch.store(1, Ordering::SeqCst);
            Err(results.next().unwrap())
        });
        assert!(matches!(result, Err(E::Cancelled)));
    }

    #[test]
    fn other_windows_failures_do_not_open_another_prompt() {
        let mut results = [windows::core::Error::from_hresult(HRESULT(
            0x8000_4005_u32 as i32,
        ))]
        .into_iter();
        let error = HelloSession::new(&DeviceCancellation::never())
            .prompt::<bool>("signing", || Err(results.next().unwrap()))
            .unwrap_err()
            .to_string();
        assert!(error.contains("Windows Hello failed while signing"));
        assert!(error.contains("0x80004005"));
    }

    #[test]
    fn hello_challenge_binds_vault_rotation_and_registration() {
        let binding = VaultBinding {
            vault_id: [1; 16],
            salt: [2; 16],
        };
        let challenge_a = challenge(binding, &[3; 32]);
        assert_ne!(
            challenge_a,
            challenge(
                VaultBinding {
                    salt: [4; 16],
                    ..binding
                },
                &[3; 32]
            )
        );
        assert_ne!(
            challenge_a,
            challenge(
                VaultBinding {
                    vault_id: [4; 16],
                    ..binding
                },
                &[3; 32]
            )
        );
        assert_ne!(challenge_a, challenge(binding, &[4; 32]));
    }
    #[test]
    fn hello_public_metadata_rejects_unknown_versions_and_lengths() {
        let mut metadata = Token {
            version: 1,
            nonce: [1; 32],
            wrap_nonce: [2; 24],
            wrapped: vec![0; 48],
        };
        assert!(token(&serde_json::to_vec(&metadata).unwrap()).is_ok());
        metadata.version = 2;
        assert!(token(&serde_json::to_vec(&metadata).unwrap()).is_err());
        metadata.version = 1;
        metadata.wrapped.pop();
        assert!(token(&serde_json::to_vec(&metadata).unwrap()).is_err());
        assert!(token(&vec![0; 4097]).is_err());
    }
}
