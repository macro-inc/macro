# connect_admin

## What it is

Connect's operator side: the read-only `/admin` page and its sign-in (an
emailed code and a TOTP code), the operator API's two factors
(`OperatorAuth`: an operator key and the current TOTP code), and RFC 6238 TOTP.

## Scope

- Owns: `domain::{totp, operator, models, ports}`, `inbound::{admin_router,
  operator_auth}`.
- Not here: the operator routes themselves → `connect_accounts`,
  `connect_connections`; the server layers `operator_auth` over them.

## Boundaries

- Depends on `connect_core`, `connect_site` and `connect_registry`.

## Gotchas

- Never select a token, secret or ciphertext column for `/admin`
  (`AdminStore`'s queries name their columns).
- `test-support` exposes the sign-in constants and hashes the whole-app tests
  in `connect_server` (`admin_test`) check against.
