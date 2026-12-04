# outlook_emulator

## What it is

Test support for Email and Calendar: a stateful fake of the Microsoft Graph mail
and calendar APIs and the Microsoft identity platform. The real Outlook adapter
in `email_api_client`, `email_service`, `calendar_service`, FusionAuth's
`microsoft` provider and the authentication service's Outlook link run against
it in `cargo test`, as a process, or in a local stack, without Microsoft accounts.

## Start here

- `src/lib.rs`: `OutlookEmulator`, its URLs and control methods.
- `src/seed.rs`: the seed file; `seed.example.yaml` is kept valid by a test.
- `src/graph.rs`: what every request passes (token, faults, request limit) and
  the route table; handlers in `src/graph/`.
- `src/mailbox.rs`, `src/calendar.rs`: mail state with its change sequence and
  delta rounds; calendars, series and occurrences.
- `src/sign_in.rs`, `src/oauth.rs`: sign-in pages, codes, ID tokens, token
  endpoint and the authentication-service stand-in.
- `src/control.rs`: the `/_emulator/` control API; `src/test/`: the real client
  against the emulator.

## Scope

- Owns: the Graph mail and calendar endpoints our code calls, plus what sign-in
  and Outlook linking use of the Microsoft identity platform.
- Not here: Gmail → `crates/gmail_emulator`; SQS, Postgres and other services.
- Not emulated (our code doesn't depend on it): meeting response mail, calendar
  change notifications, shared calendars, free/busy, event attachments,
  `Prefer: outlook.timezone`.

## Recipes

- In a test: `OutlookEmulator::start(Seed::parse(yaml)?)`, then
  `OutlookApiClientRepository::for_graph_url(..)` with `emulator.graph_url()`
  and `emulator.access_token("a@example.com")`.
- Run it standalone: `cargo run -p outlook_emulator -- --seed <file>`. A local
  stack runs it as a sidecar (`xtask_local`'s `microsoft_emulator.rs`).
- Point services at it with the `OVERRIDE_MICROSOFT_GRAPH_URL`,
  `OVERRIDE_MICROSOFT_LOGIN_URL`, `OVERRIDE_MICROSOFT_LOGIN_PAGE_URL` and
  `OVERRIDE_AUTH_SERVICE_URL` overrides; use `--public-url` and `--browser-url`
  when services and the browser reach it at different addresses.
- Drive scenarios through `/_emulator/`: deliver mail, edit as Outlook would,
  inject faults (`/_emulator/faults`), advance the clock, read the request and
  notification logs. Each route calls the `OutlookEmulator` method of the same
  purpose.
- Add a Graph endpoint: a `Route` variant in `src/fault.rs` → an arm in
  `src/graph.rs` that calls `ctx.enter(route)` first → a handler in
  `src/graph/` → a test in `src/test/` using the real client.

## Checks

- `cargo test -p outlook_emulator`

## Gotchas

- It listens only where told (`127.0.0.1` by default); never give it real mail
  or real tokens.
- Responses are Graph's shapes, built in `src/render.rs`, never from
  `models_email` types.
- Unknown query options, `$filter`/`$expand`/`$select` forms and paths answer
  400. Add support rather than loosening this, or a new query our code sends
  would pass silently.
- `POST`/`PATCH` without a length answers 411, as Graph does: a bodyless `send`
  must still send `Content-Length: 0`.
- Mirrors Graph quirks our code must handle: attachment `size` exceeds the file
  length, written subjects are cut to 255 characters, and paging links stay on
  the emulator's own origin.
- Event times use IANA zones only; a Windows zone name in `start`/`end` is 400.
- Seeds don't create guest copies of a meeting: seed each mailbox's copy with
  the same `iCalUId` and `organizer`.
- Subscriptions need HTTPS notification URLs unless started with
  `--allow-http-notification-urls`.
- ID tokens name Microsoft's issuer (FusionAuth accepts only that) and use the
  real clock; everything else follows the emulator's clock.
- The signing key is generated per emulator; never commit one.
- The authentication-service stand-in is not a Microsoft API; it answers like
  the real internal routes (404 unknown link, 401 revoked grant).
- Wait for events with `wait_for_notifications`; don't add sleep loops.

## Related

- `crates/email_api_client/AGENTS.md` · `.agents/rules/config-and-service-urls.md`
- Docs: `docs/design/outlook-email-support.md`
