# connect_admin

## What it is

Connect's operator side: the read-only `/admin` page and its sign-in (an
emailed code and a TOTP code), the operator API's two factors
(`OperatorAuth`: an operator key and the current TOTP code), and RFC 6238 TOTP.

## Scope

- Owns: `domain::{sign_in, dashboard, totp, operator, models, ports}`, `inbound::{admin_router, operator_auth}`, `templates/`.
- `domain::sign_in::SignIn` decides sign-in: who may get a code, both factors,
  attempts, sessions, the throttles. `domain::dashboard::Dashboard` reads the
  page's data. The inbound
  adapter parses forms and cookies, picks the client IP bucket, answers every
  login the same before `request_code` runs, and renders.
- Not here: the operator routes themselves → `connect_accounts`,
  `connect_connections`; the server layers `operator_auth` over them.

## Boundaries

- Depends on `connect_core` and, for `inbound`, `connect_site` (layout
  filters, `render_template`, `version`) and `connect_registry`. No other
  domain crate.
- Ports: `AdminStore` (implemented by `connect_store::PgAdminStore`) and
  `Mailer` (`connect_server::outbound::ses::SesMailer`). Both are
  `#[async_trait]` because they're held as `Arc<dyn _>`; their signatures are
  fixed for the Connect move.
- The domain builds without default features (no axum, http or askama).

## Gotchas

- Never select a token, secret or ciphertext column for `/admin`
  (`AdminStore`'s queries name their columns).
- Logs and spans name outcomes and opaque ids only: never an address (not even
  the operator's), a typed input, a code, a session token, or a `MailError`'s
  text (the mailer logs its own failure kind). `sign_in/test.rs` captures the
  log to check it.
- Routes, status codes, the cookie and page text are frozen. Pages render from
  `templates/*.html` (askama); escape values with `filters::text` or
  `filters::attr` (`connect_site::render::filters`), and keep each text run on
  one line so a template change moves only whitespace between tags. Table rows
  and options stay short `format!` fragments passed in with `|safe`.
- Pages are pinned by `snapshots/` (insta; `INSTA_UPDATE=always`, then read
  the diff) and `connect_server`'s ignored `dump_admin_pages`.
- `test-support` exposes the sign-in constants and hashes the whole-app tests
  in `connect_server` (`admin_test`) check against.
