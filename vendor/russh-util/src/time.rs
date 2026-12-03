// Modified by Nocterm: use Jiff for the WASM wall-clock implementation.
#[cfg(not(target_arch = "wasm32"))]
pub use std::time::Instant;

#[cfg(target_arch = "wasm32")]
pub use wasm::Instant;

#[cfg(target_arch = "wasm32")]
mod wasm {
    #[derive(Debug, Clone, Copy)]
    pub struct Instant {
        inner: jiff::Timestamp,
    }

    impl Instant {
        pub fn now() -> Self {
            Instant {
                inner: jiff::Timestamp::now(),
            }
        }

        pub fn duration_since(&self, earlier: Instant) -> std::time::Duration {
            self.inner
                .duration_since(earlier.inner)
                .try_into()
                .expect("Duration is negative")
        }
    }
}
