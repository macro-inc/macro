# gmail_client

## What it is

Backs the Email feature's Gmail sync: a thin Gmail API client, `GmailClient`,
wrapping per-area modules (messages, threads, labels, filters, history,
contacts, watch) behind a single public facade; most modules are
`pub(crate)`.

## Start here

- `src/lib.rs`: `GmailClient`, its constructors (`new` and `without_watch`
  read Google's hosts from the typed `GmailApiUrl`, `GooglePeopleApiUrl` and
  `GoogleOauthCertsUrl`, so `OVERRIDE_*` can point a service at
  `crates/testing/gmail_emulator`; `new_with_urls` takes them directly, for tests), and
  `sanitize_error_body` — every error body is redacted (emails) and
  length-capped before it can reach logs.
- `src/auth.rs`: Google JWT verification for push notifications.
- `src/watch.rs`: Gmail push notification (`users.watch`) setup.
- `src/test.rs` + each module's own `test.rs`: `wiremock`-backed HTTP tests,
  one server per test via `new_with_urls`. Tests of behaviour over time (sync,
  history, push) belong in `crates/testing/gmail_emulator`, which runs this client
  against a stateful fake.

## Scope

- Owns: typed request/response calls against the Gmail REST API.
- Not here: Macro's email domain model or sync orchestration →
  `email_types` (the wire types this crate returns), `email_service`.

## Boundaries

- Depends on: `email_types` for request and response types and `service_urls`
  for the Gmail API, Google OAuth certificates, and Google People API endpoints.
- Used by: `email_service`, `email_api_client_outbound`.

## Recipes

- Add a new Gmail endpoint: new or existing `src/<area>.rs` function →
  `pub(crate) mod` it in `src/lib.rs` → re-export only what callers need →
  `wiremock` test in `src/<area>/test.rs`.

## Checks

- `cargo test -p gmail_client`.

## Gotchas

- Any new error path should go through `sanitize_error_body` (or an
  equivalent) before logging — Gmail error bodies can contain email addresses.
- Decode JSON responses with `decode_json_response` (`src/error.rs`): a
  failure names the JSON path and a missing field's name, never serde's
  message, which quotes the value, and a body cut off mid-read is a transport
  error, so it is retried. Gmail's schema makes most response fields
  optional, so a wire field that Gmail can omit gets `#[serde(default)]` or an
  `Option`; one required field Gmail leaves out fails the whole response.
- Requests time out after 60 s (`REQUEST_TIMEOUT`). The email service's
  Gmail request gate holds a permit for each call and sizes its lease above
  this (`PERMIT_MS` in `gmail_gate.rs`); keep the two in step.
- History and contacts are fetched one page per call (`get_history_page`,
  `get_contacts_page`, `get_other_contacts_page`) so each page takes its own
  gate permit. Don't add methods that loop over pages here.

## Related

- Rules: `.agents/rules/config-and-service-urls.md`
