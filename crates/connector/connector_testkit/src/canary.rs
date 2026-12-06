//! Canary secrets: every fake secret is a unique string a scan can find.

use std::sync::{Arc, Mutex};

/// Mints canaries and finds them in anything that left the core.
#[derive(Clone)]
pub struct Canaries {
    inner: Arc<Mutex<State>>,
}

struct State {
    seed: u64,
    minted: Vec<String>,
}

impl Canaries {
    /// A canary source. The same seed mints the same canaries in the same order.
    pub fn new(seed: u64) -> Self {
        Canaries {
            inner: Arc::new(Mutex::new(State {
                seed,
                minted: Vec::new(),
            })),
        }
    }

    /// A new canary, safe in URLs, headers, JSON and form bodies unescaped,
    /// e.g. `cnry_access_3f9a1c2e7b4d5a60`. `label` says what it stands for.
    pub fn mint(&self, label: &str) -> String {
        let _ = (label, &self.inner);
        todo!("Canaries::mint")
    }

    /// Every canary minted so far.
    pub fn all(&self) -> Vec<String> {
        todo!("Canaries::all")
    }

    /// The canaries that appear in `text`, raw or in a common encoding
    /// (percent-encoded, base64 at any alignment, as in a Basic header).
    pub fn found_in(&self, text: &str) -> Vec<String> {
        let _ = text;
        todo!("Canaries::found_in")
    }

    /// Panics, naming `what` and every canary found, if any appears in `text`.
    pub fn assert_absent(&self, what: &str, text: &str) {
        let _ = (what, text);
        todo!("Canaries::assert_absent")
    }
}

impl State {
    #[expect(dead_code, reason = "skeleton: filled in by the testkit builder")]
    fn parts(&self) -> (u64, &[String]) {
        (self.seed, &self.minted)
    }
}
