//! Canary scans: every fake secret is a canary, so finding none in what left
//! the core proves no credential did.

use std::fmt::Debug;
use std::sync::{LazyLock, PoisonError};

use regex::Regex;

use super::World;

/// Marks a noted text as a browser transcript line.
const TRANSCRIPT: &str = "browser transcript";

/// A `confirm` code in a URL's query, as a noted landing or `Done` screen
/// carries it.
static CONFIRM_IN_QUERY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"([?&\x22]confirm=)[^&\s#\)\]\}\x22]+").unwrap_or_else(|e| panic!("{e}"))
});

/// `text` with every confirm code in a URL query hidden: the code belongs
/// in Macro's landing, which the helpers note, and nowhere else, so the
/// scans look for it everywhere but there.
fn hide_confirm(text: &str) -> String {
    CONFIRM_IN_QUERY
        .replace_all(text, "${1}<confirm>")
        .into_owned()
}

impl World {
    /// Remembers `value`'s `Debug` as something that left the core, for
    /// [`World::assert_no_canary_leaked`]. The world's helpers note every
    /// value they return; tests note what they get by other means.
    pub fn note(&self, what: &str, value: &dyn Debug) {
        self.exits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(hide_confirm(&format!("{what}: {value:?}")));
    }

    /// Remembers what a browser was shown.
    pub fn note_transcript(&self, lines: &[String]) {
        let mut exits = self.exits.lock().unwrap_or_else(PoisonError::into_inner);
        exits.extend(
            lines
                .iter()
                .map(|l| hide_confirm(&format!("{TRANSCRIPT}: {l}"))),
        );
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
    /// stored config as callers would see them, requests sent to hosts no
    /// vendor serves (method, URL, headers and body), everything the process
    /// logged through `tracing` since this world was made (events and span
    /// fields, [`crate::canary::logs`]), and everything noted (errors,
    /// `Debug` of returned values, screens, session outcomes, response heads
    /// and bodies, browser transcripts and landings).
    ///
    /// Transcripts are scanned in full: the browser and
    /// [`World::consent_at_vendor`] hide the vendor's code on its way back,
    /// so a code anywhere in a transcript was put there by the service.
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
        for stray in self.vendor.strays() {
            self.canaries.assert_absent(
                "a request to a host no vendor serves",
                &format!(
                    "{} {} {:?} {}",
                    stray.method,
                    stray.url,
                    stray.headers,
                    String::from_utf8_lossy(&stray.body)
                ),
            );
        }
        for text in self.exits() {
            let found = self.canaries.found_in(&text);
            assert!(
                found.is_empty(),
                "leaked canary secrets {found:?} in {text}"
            );
        }
        let logged = self.canaries.logged();
        let found = self.canaries.found_in(&logged.join("\n"));
        if !found.is_empty() {
            for line in &logged {
                self.canaries.assert_absent("tracing output", line);
            }
            panic!("tracing output leaked canary secrets {found:?} across lines:\n{logged:#?}");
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
}

#[cfg(test)]
mod test;
