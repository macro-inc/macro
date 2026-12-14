# gmail_emulator

Test support for Email and Calendar: a stateful fake of the Google APIs our code calls
(Gmail, People, OAuth/sign-in, Calendar, push). The real Google clients, `email_service`,
`calendar_service` and FusionAuth's Google providers run against it in `cargo test`, as a
process, or in a local stack. Add an endpoint only once our code calls it. Microsoft Graph
→ `crates/testing/outlook_emulator`.

## Recipes

- In a test: `GmailEmulator::start(Seed::with_mailboxes([...]))`, then point the real
  client at `emulator.gmail_url()` (etc.) with `emulator.access_token(email)`.
- A local stack runs it as a sidecar (`xtask_local`'s `google_emulator.rs`) and sets every
  `OVERRIDE_*` URL; elsewhere set the typed overrides yourself
  (`.agents/rules/config-and-service-urls.md`).
- New Gmail endpoint: a `Route` with quota units in `src/fault.rs` → a handler through
  `gate::mailbox_request` in `src/gmail_routes.rs` → a test in `src/test/` with the real
  client. Calendar: `src/calendar_routes.rs` and `src/test/calendar/`.
- `rename_label(email, label_id, name)` mimics a rename in Gmail's own client;
  `unlist_label(email, label_id)` drops a label from `labels.list` but leaves the id on
  its messages, as Gmail does for labels deleted long ago. Both are Rust methods only (no
  `/_emulator/` route) and record no history.

## Checks

- `just rust-test -p gmail_emulator`

## Gotchas

- Listens on `127.0.0.1`; never give it real mail or tokens. The signing key is
  generated per emulator; never commit one.
- Responses are Google's shapes (absent fields omitted, extra fields kept); never build
  them from `models_email` types.
- Push tokens use the real clock (the verifier reads it); everything else follows the
  emulator's clock (`/_emulator/clock/advance`).
- State is in memory: a restarted process forgets mail, grants and watches, so linked
  mailboxes get no pushes until they watch again.
- Wait on events (`wait_for_push_deliveries`), never sleep loops. `q` supports only the
  operators in `src/query.rs`.
- Events are stored as Google's JSON and patched as Google does (`null` removes, objects
  merge, arrays replace); ids must be base32hex. Guest copies update at once unless a
  test holds them (`hold_event_copies`) to mimic Google's lag.
- Not emulated: invitation mail, ACLs and shared calendars, free/busy, `updatedMin`/`q`
  on `events.list`, `_R` split-series ids. Unchecked guesses: patching a deleted event
  (400), `events.instances` of a single event, a guest's forbidden change (403).
- Faults on routes without a mailbox token answer before anything changes; a fault
  naming a mailbox answers after the request took effect.
