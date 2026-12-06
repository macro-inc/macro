# Connect API

## What it is

The Macro Connect HTTP service. It serves the public catalog, creates OAuth
connect sessions, handles vendor callbacks, and stores and refreshes encrypted
grants in Connect's own Postgres database.

## Start here

- `src/main.rs`: router, customer auth middleware, catalog response, OpenAPI, CLI, and startup. Customer-facing wire types come from `connect_client::wire`; catalog OAuth labels derive from registry registration.
- `src/accounts.rs`, `src/domain/accounts.rs`, `src/outbound/account_store.rs`: customer self-service (`/v1/account*`), the operator API (`/v1/operator/*`), and request metering.
- `src/mcp.rs`: customer-authenticated MCP gateway, streaming response, and retry handling.
- `src/mcp/api_connector.rs`, `src/mcp/api_connector/google_drive.rs`, `src/outbound/google_drive.rs`: Connect's own MCP server for `connector = "api"` apps, over the vendor's REST API.
- `src/domain.rs` and `src/domain/oauth.rs`: connection and OAuth use cases,
  redirect-origin policy, grant cipher, and repository ports.
- `src/outbound.rs` and `src/outbound/oauth*.rs`: Connect Postgres repository,
  vendor OAuth adapter, and KMS/local envelope encryption.
- `src/outbound/oauth/discovery.rs`: vendor authorization server discovery,
  Connect's own (rmcp 3 refuses issuers Connect takes by origin); rmcp is
  used for client registration and authorization URLs only.
- `src/outbound/mcp.rs`: shared vendor HTTP client and trace propagation for the gateway.
- `migrations/`: Connect-only SQLx schema.
- `pages/`: body fragments of the homepage, privacy policy and terms (`/`, `/privacy`, `/terms`, which vendor app reviews link to), and Slack page, plus `site.css` and `llms.txt`, all rendered through `src/site.rs`, the one layout: a page of the site calls `site::page`, a page of a connect flow `site::bare`.
- `src/signup.rs`, `src/signup/page.rs`: self-serve signup (`/v1/signup`, `/signup`), open only where `CONNECT_SIGNUP_DAILY_LIMIT` is set. Email is the only required field; per-IP, per-email, and daily limits answer 429 `signup_limit`. Open signup needs `CONNECT_ADMIN_EMAIL_FROM` (startup fails without it).
- `src/email_verification.rs`: the single-use link signup mails (`/verify`), resends (`POST /v1/account/email/verification`), and the `email_unverified` gate (`require_verified_email` in `main.rs`) on connect sessions, token export, and the gateway.
- `src/catalog_page.rs`: public `/catalog` page, rendered from the entries the API serves. No user data.
- `src/admin.rs`, `src/outbound/admin_store.rs`, `src/outbound/ses.rs`: read-only `/admin` page, its Postgres, and the SES mailer (admin codes and verification links).
- `Dockerfile`: multi-stage standalone container build from the repository root.
- `../../crates/connect_registry/src/lib.rs`: embedded app model and validation.

## Scope

- Owns: HTTP routes, customer accounts and keys, usage, connections, and encrypted grants for the Connect API.
- Not here: registry authoring → `connect_registry`; platform setup → `connect_platform`.

## Boundaries

- Depends on: `connect_registry`, `connect_platform`, `connect_client::wire`, third-party crates, and generated `workspace-hack`.
- Used by: public HTTP clients.

## Recipes

- Run locally: from the repo root in `nix develop`, `connect/tooling/local.sh up` (`just connect-local up`) starts Postgres 17 from `connect/docker-compose.yml`, the mock vendors and `connect_api`, and prints Connect's URL and a local customer key; then request `<url>v1/catalog`. Set `CONNECT_PORT` to pick the port, `CONNECT_DATABASE_URL` to use a running Postgres instead. See `../../connect/docs/runbooks/bootstrap.md` for the customer creation command.
- Set `CONNECT_PUBLIC_URL` to the Connect host root. Only live `own_app` entries need `<ID>_CLIENT_ID` and
  `<ID>_CLIENT_SECRET` at startup. Set `CONNECT_KMS_KEY_ID` for KMS grants, or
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
- Set `PORT` to change the listener port; set `OTEL_EXPORTER_OTLP_ENDPOINT` to export spans.
- Config keys read at startup: `DATABASE_URL`, `CONNECT_PUBLIC_URL`, own-app
  credentials, `CONNECT_KMS_KEY_ID` or `CONNECT_LOCAL_WRAPPING_KEY` (one
  required), `PORT` (default 8080), and the optional
  `CONNECT_OPERATOR_KEY_HASHES`, `CONNECT_ADMIN_TOTP_SECRET`, `OTEL_*`, and `RUST_LOG` settings. `APP_SECRETS_JSON` is the sole source when present.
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

- `cargo nextest run --all-features -p connect_service`
- `cargo clippy -p connect_service --all-features --all-targets -- -D warnings`

## Gotchas

- Database tests create each database from `template0` because CI pre-migrates
  `template1` with Macro's schema and migration history, which conflicts with
  Connect's separate migrator.
- `email_address` accepts `<a@b.c>` even with display text off, so
  `allowed_email` also requires the parsed address to equal the input.
