//! Canary scans: every fake secret the vendor mints is a canary, so finding
//! none in what left the service, or in what it stored outside a seal,
//! proves no credential did.

use crate::rows;
use crate::stack::Stack;

/// `text` with every `confirm` code in a URL query hidden. The code belongs
/// in Macro's landing (a 303's `Location`, a continue page, the browser's
/// last stop), which is noted, and nowhere else; once read it is a canary
/// ([`Stack::land`]), so the scans look for it everywhere but there.
pub(crate) fn hide_confirm(text: &str) -> String {
    lazy_regex::regex_replace_all!(r#"([?&;"]confirm=)[^&\s#)\]}"]+"#, text, |_, head: &str| {
        format!("{head}<confirm>")
    })
    .into_owned()
}

impl Stack {
    /// Panics naming the leak if any canary appears in:
    ///
    /// - every HTTP answer either router gave (status, headers, body) and
    ///   every page the browser was shown;
    /// - every row of every table, as JSON text (the events outbox and audit
    ///   log included), and the raw bytes of every sealed column (a sealed
    ///   credential, `FlowState` or DCR client secret must hold no canary in
    ///   plaintext);
    /// - requests the service sent to hosts no vendor serves;
    /// - everything the process logged through `tracing` since the stack
    ///   was made.
    pub async fn assert_no_canary_leaked(&self) {
        for text in self.exits() {
            self.canaries.assert_absent("an HTTP answer", &text);
        }
        for table in rows::TABLES {
            for row in rows::rows_as_text(&self.pool, table).await {
                self.canaries
                    .assert_absent(&format!("a row of {table}"), &row);
            }
        }
        let needles = self.canaries.needles();
        for (what, bytes) in rows::sealed_columns(&self.pool).await {
            for needle in &needles {
                assert!(
                    !bytes.windows(needle.len()).any(|w| w == needle.as_bytes()),
                    "{what} holds {needle} in plaintext"
                );
            }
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
        let logged = self.canaries.logged();
        let found = self.canaries.found_in(&logged.join("\n"));
        assert!(
            found.is_empty(),
            "tracing output leaked canary secrets {found:?}:\n{logged:#?}"
        );
    }
}
