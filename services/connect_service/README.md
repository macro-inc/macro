# Connect API

## What it is

The Macro Connect HTTP service. It serves the public catalog, creates OAuth
connect sessions, handles vendor callbacks, and stores and refreshes encrypted
grants in Connect's own Postgres database.

## Start here

- `src/main.rs`: the binary: arguments, config, telemetry, dispatch.
- `crates/connect_server`: config (`config.rs`), the router composed from each
  context's (`router.rs`), OpenAPI (`openapi.rs`), startup (`run.rs`), the CLI
  subcommands (`cli.rs`), vendor mocks, the SES mailer, and the whole-app tests.
- `crates/connect_accounts`: customer self-service (`/v1/account*`), the
  operator API's customer routes, metering, signup and email verification.
- `crates/connect_connections`: the catalog, connect sessions and pages,
  vendor OAuth and its callbacks (`outbound/oauth/discovery.rs` is Connect's
  own authorization server discovery), grant encryption and refresh, a
  customer's connections and users, and the connect funnel.
- `crates/connect_gateway`: the customer-authenticated MCP gateway, streaming
  responses, retries, and the shared vendor MCP client.
- `crates/connect_api_connectors`: Connect's own MCP servers for
  `connector = "api"` apps over the vendor's REST API, and Slack App Homes.
- `crates/connect_admin`: the read-only `/admin` page and the operator API's
  two factors (operator keys, TOTP).
- `crates/connect_site`: the one layout (`render::page` for a page of the site,
  `render::bare` for a connect flow), `pages/`, `/catalog`, security headers.
- `crates/connect_store`: `migrations/` (Connect-only SQLx schema) and every
  query, behind each context's storage port.
- `crates/connect_core`: the domain error, shared values, ports between
  contexts, the vendor retry policy.
- `../../crates/connect_registry/src/lib.rs`: embedded app model and validation.

## Scope

- Owns: the `connect_api` binary.
- Not here: registry authoring → `connect_registry`; everything else → the
  crates above.

## Boundaries

- Depends on: `connect_server`, `connect_registry`, `macro_entrypoint`.
- Used by: public HTTP clients.

## Recipes

- Run locally: from the repo root in `nix develop`, `connect/tooling/local.sh up` (`just connect-local up`) starts Postgres 17 from `connect/docker-compose.yml`, the mock vendors and `connect_api`, and prints Connect's URL and a local customer key; then request `<url>v1/catalog`. Set `CONNECT_PORT` to pick the port, `CONNECT_DATABASE_URL` to use a running Postgres instead. See `../../connect/docs/runbooks/bootstrap.md` for the customer creation command.
- Set `CONNECT_PUBLIC_URL` to the Connect host root. Only live `own_app` entries need credentials at startup, from
  `CONNECT_OWN_APP_CREDENTIALS` or their old `<ID>_CLIENT_ID` and
  `<ID>_CLIENT_SECRET`. Set `CONNECT_KMS_KEY_ID` for KMS grants, or
  `CONNECT_LOCAL_WRAPPING_KEY` to a base64-encoded 32-byte key for local
  development. Startup fails without these values.
- `create-customer <name> --redirect-origin <origin>` accepts a repeatable
  origin and prints the customer API key once.
  `set-redirect-origins <customer_id> <origin>...` replaces the allowlist.
  Origins are HTTPS except for HTTP localhost and 127.0.0.1.
- `GET /v1/catalog` is public and lists live apps. `status=pending|all`, `access`,
  and `client_registration` select from the whole registry; a bad value is a 400.
  `GET /v1/catalog/{id}` reads one app, whatever its status. Macro's Pipedream
  migration reads `pipedream_app_slugs`, and `oauth_client` keeps its two values
  because Macro's copy of the client decodes only those.
- Customer clients create sessions at `POST /v1/connect-sessions`. The browser
  follows the returned URL through vendor consent and callback; token export
  refreshes grants expiring within 60 seconds. A session may omit
  `redirect_url`; the user then ends on Connect's own `/connected` page.
- Customer clients list all connections with `GET /v1/connections` (newest first,
  `limit` 1–500, opaque `cursor`, optional `app_id` and `status`) and read counts
  with `GET /v1/connections/summary`. Both require the customer key and scope
  results to that customer. Invalid listing parameters return 400.
- Customer clients list connected users with `GET /v1/users` (ordered by first
  connection, `limit` 1–500, opaque `cursor`, optional `app_id` and `status`).
  Each user includes all their connections; filters select users with a matching
  connection and do not trim the returned connection list.
- Customer agents call `POST`, `GET`, or `DELETE`
  `/v1/users/{external_user_id}/mcp/{app_id}` with their customer key. The gateway
  forwards MCP traffic to a connected live app, refreshes once on vendor 401
  when the request body can be replayed, and returns `409 needs_reauth` after
  a second 401.
- A customer manages itself with its key: `GET`/`PATCH /v1/account` (name,
  redirect origins, account email; JSON `null` clears the email),
  `GET`/`POST /v1/account/keys`, `DELETE /v1/account/keys/{key_id}` (409
  `last_key` for the only active key), and `GET /v1/account/usage`
  (`period=YYYY-MM`, a UTC month, the current one by default; a bad value is
  400 `invalid_period`). A new key's secret is in the
  create response and nowhere else.
- The operator provisions customers under `/v1/operator/*`: create, list, read,
  and `PATCH` a customer (status, and what the customer can change), mint and
  revoke its keys, and read its usage.
  Operator keys are `cop_` plus 43 base64url characters and are never stored:
  `CONNECT_OPERATOR_KEY_HASHES` holds the lowercase hex SHA-256 of each,
  comma-separated. Every operator request also needs a second factor: the
  current TOTP code (RFC 6238, SHA1, 30 s, 6 digits, one step of skew) for
  `CONNECT_ADMIN_TOTP_SECRET` in `x-connect-operator-otp`. Without the hashes
  or the secret, every operator route is a 404; a wrong or missing key or code
  is a 401. `mint-operator-key` prints a new key and then its hash,
  `mint-totp-secret` a new base32 secret, and `totp-code` the current code for
  a secret read from stdin; none needs config or a database.
- `customer_auth` puts the customer id (`Uuid`) and the key used (`ApiKeyId`)
  in the request extensions. A suspended customer's key gets 403
  `customer_suspended`.
- Metering: `accounts::meter` runs after `customer_auth` on every customer-key
  route and counts each 2xx response in `usage_daily` by key, UTC day, and kind
  (`mcp_request`, `token_export`, `connect_session`, `api_request`). A route
  added to that router is metered as `api_request` without more work; a new
  kind is a new `UsageKind` and an arm in `usage_kind`. `usage_users` holds
  each active user once per UTC month: the user of a 2xx gateway request or
  token export, of a new connect session, and of an OAuth callback that
  connects. A metering write that fails is logged and never fails the request.
- Set `PORT` to change the listener port; with `ENVIRONMENT=local`, set `OTEL_EXPORTER_OTLP_ENDPOINT` to export spans.
- Config keys read at startup: `DATABASE_URL`, `CONNECT_PUBLIC_URL`, own-app
  credentials, `CONNECT_KMS_KEY_ID` or `CONNECT_LOCAL_WRAPPING_KEY` (one
  required), `PORT` (default 8080), and the optional
  `CONNECT_OPERATOR_KEY_HASHES`, `CONNECT_ADMIN_TOTP_SECRET`, `OTEL_*`, and `RUST_LOG` settings. `APP_SECRETS_JSON` is the sole source of Connect's keys when present (`crates/connect_server/src/config.rs`, `ConnectEnv`).
- `/admin` is a read-only page across all customers, routed only when
  `CONNECT_ADMIN_EMAIL_FROM` and `CONNECT_ADMIN_TOTP_SECRET` are both set
  (otherwise 404). Only Connect's operator account, connect@macro.com, signs
  in, with two factors: an emailed code and the current TOTP code; a miss on
  either spends one of the code's attempts, and a session for any other
  address is refused. Logged-out `GET /admin` is a 401 with
  the login form and no data. Login answers the same for every address, and its
  work runs in a spawned task, so a test waits on the fake mailer, not the
  response. Codes and session tokens are stored only as hashes, and never logged.
  Never select a token, secret, or ciphertext column for this page. Its
  month section shows each customer's status, active keys, and the month's
  active users and requests.
- On startup, `connect_api` applies its own SQLx migrations. Local Compose
  creates the dedicated `connect` database; deployed bootstrap is in
  `../../connect/docs/runbooks/bootstrap.md`.

## Checks

- `cargo nextest run -p connect_server` (and each context crate)
- `cargo clippy -p connect_server -p connect_service --all-targets -- -D warnings`

## Gotchas

- Database tests create each database from `template0` because CI pre-migrates
  `template1` with Macro's schema and migration history, which conflicts with
  Connect's separate migrator.
- `email_address` accepts `<a@b.c>` even with display text off, so
  `allowed_email` also requires the parsed address to equal the input.
