//! Canary secrets: every fake secret is a unique string a scan can find.

use std::sync::{Arc, Mutex, PoisonError};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

/// Mints canaries and finds them in anything that left the core.
#[derive(Clone)]
pub struct Canaries {
    inner: Arc<Mutex<State>>,
}

struct State {
    rng: StdRng,
    minted: Vec<String>,
}

impl Canaries {
    /// A canary source. The same seed mints the same canaries in the same order.
    pub fn new(seed: u64) -> Self {
        let rng = StdRng::seed_from_u64(seed ^ 0xca5a_51e5);
        Canaries {
            inner: Arc::new(Mutex::new(State {
                rng,
                minted: Vec::new(),
            })),
        }
    }

    /// A new canary, safe in URLs, headers, JSON and form bodies unescaped,
    /// e.g. `cnry_access_3f9a1c2e7b4d5a60`. `label` says what it stands for.
    pub fn mint(&self, label: &str) -> String {
        let label: String = label
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect();
        let mut state = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let canary = format!("cnry_{label}_{:016x}", state.rng.random::<u64>());
        state.minted.push(canary.clone());
        canary
    }

    /// Adds a secret made elsewhere (a PEM key a canary can't stand in for)
    /// to the scan set: `found_in` looks for it like a canary.
    pub fn register(&self, secret: &str) {
        let mut state = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        state.minted.push(secret.to_owned());
    }

    /// Every canary minted or registered so far.
    pub fn all(&self) -> Vec<String> {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .minted
            .clone()
    }

    /// The canaries that appear in `text`, raw or in a common encoding
    /// (percent-encoded, base64 at any alignment, as in a Basic header).
    pub fn found_in(&self, text: &str) -> Vec<String> {
        self.all()
            .into_iter()
            .filter(|c| appears(c, text))
            .collect()
    }

    /// Panics, naming `what` and every canary found, if any appears in `text`.
    pub fn assert_absent(&self, what: &str, text: &str) {
        let found = self.found_in(text);
        assert!(
            found.is_empty(),
            "{what} leaked canary secrets {found:?}:\n{text}"
        );
    }
}

/// Whether `canary` is in `text` as itself or base64-encoded at any of the
/// three byte alignments (canaries are `[a-z0-9_]`, so percent-encoding
/// leaves them unchanged).
fn appears(canary: &str, text: &str) -> bool {
    if text.contains(canary) {
        return true;
    }
    (0..3).any(|skip| {
        let bytes = canary.as_bytes();
        // Encode with `skip` leading pad bytes, then drop the characters that
        // depend on them and the possibly partial last group.
        let mut padded = vec![0u8; skip];
        padded.extend_from_slice(bytes);
        [STANDARD.encode(&padded), URL_SAFE.encode(&padded)]
            .iter()
            .any(|enc| {
                let start = if skip == 0 { 0 } else { (skip * 8).div_ceil(6) };
                let usable = (padded.len() / 3) * 4;
                usable > start + 8 && text.contains(&enc[start..usable])
            })
    })
}

#[cfg(test)]
mod test;
