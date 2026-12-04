# gmail_emulator

## What it is

Test support for Email and Calendar: a stateful fake of the Google APIs our
email, calendar and sign-in code call (Gmail, People, OAuth/sign-in, Calendar,
push). The real `gmail_client`, `email_api_client`, `calendar_events`'
Google adapter, `email_service`, `calendar_service` and FusionAuth's Google
providers run against it in `cargo test`, as a process, or in a local stack.

## Start here

- `src/lib.rs`: `GmailEmulator`, its URLs and control methods;
  `src/control.rs`: the `/_emulator/…` control API (one route per method).
- `src/seed.rs` + `seed.example.yaml` (kept valid by a test).
- `src/mailbox.rs`, `src/state.rs`: mail, labels, history, delivery, clock.
- `src/calendar.rs` (+ `src/calendar/`), `src/calendar_routes.rs`: calendars,
  recurrence, guest copies, sync tokens, push channels.
- `src/gate.rs`, `src/fault.rs`: token checks, injected faults, quota.
- `src/sign_in.rs`, `templates/`: the account chooser, codes, ID tokens.
- `tests/calendar_spans.rs`: Google adapter span contract (own test binary).

## Scope

- Owns: only the Google endpoints our code calls; add one when the code
  starts calling it, not before.
- Not here: Microsoft Graph → `crates/outlook_emulator`; other Macro services.

## Recipes

- In a test: `GmailEmulator::start(Seed::with_mailboxes([...]))`, then point
  the real client at `emulator.gmail_url()` (etc.) with
  `emulator.access_token(email)`.
- A local stack runs it as a sidecar
  (`tooling/xtask/crates/xtask_local/src/local/google_emulator.rs`) and sets
  every `OVERRIDE_*` URL; outside one, set the typed overrides from
  `.agents/rules/config-and-service-urls.md` yourself.
- New Gmail endpoint: a `Route` with quota units in `src/fault.rs` → a handler
  through `gate::mailbox_request` in `src/gmail_routes.rs` → a test in
  `src/test/` using the real client. Calendar: `src/calendar_routes.rs` and
  `src/test/calendar/`.

## Checks

- `cargo test -p gmail_emulator`

## Gotchas

- Listens on `127.0.0.1` by default; never give it real mail or tokens.
- Responses are Google's shapes (absent fields omitted, extra fields kept);
  never build them from `models_email` types.
- Push tokens use the real clock (the verifier reads it); everything else
  follows the emulator's clock (`/_emulator/clock/advance`).
- The signing key is generated per emulator; never commit one.
- State is in memory: a restarted process forgets delivered mail, grants and
  watches, so linked mailboxes get no pushes until they watch again.
- Wait on events (`wait_for_push_deliveries`), never sleep loops.
- `q` supports only the operators in `src/query.rs`.
- Events are stored as Google's JSON and patched as Google does (`null`
  removes, objects merge, arrays replace); ids must be base32hex.
- Guest copies update at once unless a test holds them
  (`hold_event_copies`/`release_event_copies`) to mimic Google's lag.
- Not emulated: invitation mail, ACLs and shared calendars, free/busy,
  `updatedMin`/`q` on `events.list`, `_R` split-series ids. Three answers are
  guesses not checked against Google: patching a deleted event (400),
  `events.instances` of a single event, and a guest's forbidden change (403).
- Faults on routes without a mailbox token answer before anything changes; a
  fault naming a mailbox answers after the request took effect.

## Related

- Rules: `.agents/rules/config-and-service-urls.md` · `crates/gmail_client/AGENTS.md`,
  `services/email_service/AGENTS.md`, `services/calendar_service/AGENTS.md`
