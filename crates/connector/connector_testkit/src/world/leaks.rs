//! Canary scans: every fake secret is a canary, so finding none in what left
//! the core proves no credential did.

use std::collections::BTreeSet;
use std::fmt::Debug;
use std::sync::PoisonError;

use super::{CALLBACK_PATH, World};

/// Marks a noted text as a browser transcript line. An authorization code
/// rides from the vendor to the service's callback through the browser by
/// design, so a transcript may show the codes on such redirects and nothing
/// else.
const TRANSCRIPT: &str = "browser transcript";

impl World {
    /// Remembers `value`'s `Debug` as something that left the core, for
    /// [`World::assert_no_canary_leaked`]. The world's helpers note every
    /// value they return; tests note what they get by other means.
    pub fn note(&self, what: &str, value: &dyn Debug) {
        self.exits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(format!("{what}: {value:?}"));
    }

    /// Remembers what a browser was shown.
    pub fn note_transcript(&self, lines: &[String]) {
        let mut exits = self.exits.lock().unwrap_or_else(PoisonError::into_inner);
        exits.extend(lines.iter().map(|l| format!("{TRANSCRIPT}: {l}")));
    }

    /// Everything noted so far, in order.
    pub fn exits(&self) -> Vec<String> {
        self.exits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Panics naming the leak if any canary appears in anything that left
    /// the core: published events, audit entries, every connection and
    /// stored config as callers would see them, and everything noted
    /// (errors, `Debug` of returned values, screens, session outcomes,
    /// response heads, browser transcripts and landings).
    pub fn assert_no_canary_leaked(&self) {
        for event in self.events.events() {
            self.canaries
                .assert_absent("an event", &format!("{event:?}"));
        }
        for entry in self.audit.entries() {
            self.canaries
                .assert_absent("an audit entry", &format!("{entry:?}"));
        }
        for row in self.connections.rows() {
            self.canaries.assert_absent(
                "a stored connection or its config",
                &format!("{:?} {:?}", row.connection, row.config),
            );
        }
        let codes = self.codes_in_transcripts();
        for text in self.exits() {
            let found: Vec<String> = self
                .canaries
                .found_in(&text)
                .into_iter()
                .filter(|c| !(text.starts_with(TRANSCRIPT) && codes.contains(c)))
                .collect();
            assert!(
                found.is_empty(),
                "leaked canary secrets {found:?} in {text}"
            );
        }
    }

    /// Panics if a stored row holds a canary outside its seal, or if a seal
    /// holds one in plaintext.
    pub fn assert_sealed_rows_hold_no_plaintext(&self) {
        for row in self.connections.rows() {
            let id = &row.connection.id;
            let sealed = String::from_utf8_lossy(&row.sealed.0);
            self.canaries
                .assert_absent(&format!("the sealed credential of {id:?}"), &sealed);
            let raw = &row.sealed.0;
            for needle in self.canaries.needles() {
                assert!(
                    !raw.windows(needle.len()).any(|w| w == needle.as_bytes()),
                    "the sealed credential of {id:?} holds {needle} in plaintext"
                );
            }
            self.canaries.assert_absent(
                &format!("the config of {id:?}"),
                &format!("{:?}", row.config),
            );
        }
    }

    /// The `code` values on redirects to the service's callback that a
    /// browser was shown: the only secrets a transcript may carry.
    fn codes_in_transcripts(&self) -> BTreeSet<String> {
        let mut codes = BTreeSet::new();
        for line in self.exits() {
            if !line.starts_with(TRANSCRIPT) || !line.contains(CALLBACK_PATH) {
                continue;
            }
            for (at, _) in line.match_indices("code=") {
                let value: String = line[at + "code=".len()..]
                    .chars()
                    .take_while(|c| !matches!(c, '&' | '"' | '\'' | ')' | ' ' | '\n' | '#'))
                    .collect();
                codes.extend(self.canaries.found_in(&value));
            }
        }
        codes
    }
}
