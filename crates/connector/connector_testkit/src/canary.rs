//! Canary secrets: every fake secret is a unique string a scan can find.

use std::sync::{Arc, Mutex, PoisonError};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE};
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

pub mod logs;

/// Mints canaries and finds them in anything that left the core.
#[derive(Clone)]
pub struct Canaries {
    inner: Arc<Mutex<State>>,
}

struct State {
    rng: StdRng,
    secrets: Vec<Entry>,
    /// How many lines [`logs`] held when this source was made.
    log_start: usize,
}

/// One secret and every text a scan looks for to find it.
struct Entry {
    secret: String,
    forms: Vec<String>,
}

/// Lines of a registered PEM shorter than this (the last line, often a
/// few characters) are found only as part of the whole key: too short to
/// rule out a chance match in other base64.
const MIN_FRAGMENT: usize = 16;

impl Canaries {
    /// A canary source. The same seed mints the same canaries in the same
    /// order. Also starts capturing the process's `tracing` output (once per
    /// process, [`logs::capture`]), so [`Canaries::logged`] holds everything
    /// logged from now on.
    pub fn new(seed: u64) -> Self {
        logs::capture();
        let rng = StdRng::seed_from_u64(seed ^ 0xca5a_51e5);
        Canaries {
            inner: Arc::new(Mutex::new(State {
                rng,
                secrets: Vec::new(),
                log_start: logs::len(),
            })),
        }
    }

    /// Every `tracing` event and span field the process logged since this
    /// source was made, on any thread: this test's, and those of tests
    /// running alongside it.
    pub fn logged(&self) -> Vec<String> {
        let start = self.state().log_start;
        logs::since(start)
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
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
        let mut state = self.state();
        let canary = format!("cnry_{label}_{:016x}", state.rng.random::<u64>());
        state.secrets.push(Entry {
            forms: text_forms(&canary),
            secret: canary.clone(),
        });
        canary
    }

    /// Adds a secret made elsewhere (a PEM key a canary can't stand in for)
    /// to the scan set: `found_in` looks for it like a canary. A
    /// PEM-armored secret is also found by its parts, so a leak of one line
    /// (or of the key with its newlines escaped, as `Debug` prints it) is
    /// caught: each base64 body line, and the DER it encodes, in base64
    /// (standard or URL-safe, at any byte alignment) or hex.
    pub fn register(&self, secret: &str) {
        let mut forms = text_forms(secret);
        if let Some(der) = pem_body(secret) {
            for line in pem_lines(secret).filter(|l| l.len() >= MIN_FRAGMENT) {
                forms.extend(text_forms(line));
            }
            forms.extend(base64_forms(&der));
            forms.push(der.iter().map(|b| format!("{b:02x}")).collect());
        }
        forms.sort();
        forms.dedup();
        self.state().secrets.push(Entry {
            secret: secret.to_owned(),
            forms,
        });
    }

    /// Every canary minted or registered so far.
    pub fn all(&self) -> Vec<String> {
        self.state()
            .secrets
            .iter()
            .map(|e| e.secret.clone())
            .collect()
    }

    /// Every text a scan looks for: each secret in each form `found_in`
    /// knows, for scanning bytes that aren't text.
    pub fn needles(&self) -> Vec<String> {
        self.state()
            .secrets
            .iter()
            .flat_map(|e| e.forms.iter().cloned())
            .collect()
    }

    /// The canaries that appear in `text`, raw or in a common encoding
    /// (percent-encoded, base64 at any alignment, as in a Basic header), or
    /// by a part of a registered key.
    pub fn found_in(&self, text: &str) -> Vec<String> {
        self.state()
            .secrets
            .iter()
            .filter(|e| e.forms.iter().any(|f| text.contains(f.as_str())))
            .map(|e| e.secret.clone())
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

/// What a scan looks for to find `needle`: itself, percent-encoded (a
/// canary, `[a-z0-9_]`, is unchanged by that), and base64-encoded at each
/// alignment.
fn text_forms(needle: &str) -> Vec<String> {
    let mut forms = vec![
        needle.to_owned(),
        url::form_urlencoded::byte_serialize(needle.as_bytes()).collect(),
    ];
    forms.extend(base64_forms(needle.as_bytes()));
    forms.sort();
    forms.dedup();
    forms
}

/// `bytes` base64-encoded (standard and URL-safe alphabets) at each of the
/// three byte alignments they can sit at inside longer encoded data, minus
/// the characters that depend on the neighbouring bytes and the possibly
/// partial last group. None for inputs too short to find reliably.
fn base64_forms(bytes: &[u8]) -> Vec<String> {
    let mut forms = Vec::new();
    for skip in 0..3 {
        let mut padded = vec![0u8; skip];
        padded.extend_from_slice(bytes);
        let start = if skip == 0 { 0 } else { (skip * 8).div_ceil(6) };
        let usable = (padded.len() / 3) * 4;
        if usable <= start + 8 {
            continue;
        }
        for enc in [STANDARD.encode(&padded), URL_SAFE.encode(&padded)] {
            forms.push(enc[start..usable].to_owned());
        }
    }
    forms
}

/// The base64 body lines of a PEM-armored text (`-----BEGIN ...`).
fn pem_lines(pem: &str) -> impl Iterator<Item = &str> {
    pem.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("-----"))
}

/// The DER a PEM-armored text encodes, if `pem` is one.
fn pem_body(pem: &str) -> Option<Vec<u8>> {
    if !pem.trim_start().starts_with("-----BEGIN ") {
        return None;
    }
    STANDARD.decode(pem_lines(pem).collect::<String>()).ok()
}

#[cfg(test)]
mod test;
