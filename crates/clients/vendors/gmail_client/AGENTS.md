# gmail_client

Thin Gmail API client behind the `GmailClient` facade; most modules are
`pub(crate)`. `new` and `without_watch` read Google's hosts from the typed
`GmailApiUrl`, `GooglePeopleApiUrl` and `GoogleOauthCertsUrl`, so `OVERRIDE_*`
can point a service at `crates/testing/gmail_emulator`; tests use `new_with_urls`
with one `wiremock` server each.

## Gotchas

- Label rename PATCHes only `name` and ignores the returned catalog snapshot.
- Every error body goes through `sanitize_error_body` (redacts emails, caps
  length) before it can reach logs; new error paths too.
- Decode JSON with `decode_json_response` (`src/error.rs`): a failure names the
  JSON path and a missing field, never serde's message, which quotes the
  value; a body cut off mid-read is a retried transport error.
- Gmail's schema makes most response fields optional: a wire field Gmail can
  omit gets `#[serde(default)]` or an `Option`, or one missing field fails
  the whole response.
- Requests time out after 60 s (`REQUEST_TIMEOUT`); the email service's Gmail
  gate sizes its permit lease above this (`PERMIT_MS` in `gmail_gate.rs`).
  Keep the two in step.
- History and contacts are fetched one page per call so each page takes its
  own gate permit; never add methods that loop over pages here.
- Behaviour over time (sync, history, push) is tested in
  `crates/testing/gmail_emulator` against a stateful fake, not with `wiremock` here.
