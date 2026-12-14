# database_webhooks

## What it is

Incoming database webhooks: a secret URL maps JSON payloads into validated row
inserts as its creator. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Start here

- `core/src/service.rs`: creator checks, live edit receipts, payload validation.
- `core/src/mapping.rs`: column-name payload mapping and row problems.
- `inbound/src/axum_router.rs`: HTTP, program rejection, and error responses.
- `outbound/src/wiring.rs`: shared assembly over the host's databases service.

## Boundaries

- Core depends on `databases_core` and `entity_access_core` ports and models.
- Outbound owns SQLx storage and the databases adapter; inbound owns transport.
- Creating a secret URL requires the original human-credential checks. Every
  delivery rechecks the creator's current edit access before inserting rows.
- Tokens are stored as hashes and shown only once. Preserve token generation,
  prefixing, payload refusal details, and all-or-nothing inserts.

## Checks

- `just rust-test -p database_webhooks_core --all-features`
- `just rust-test -p database_webhooks_inbound --all-features`
- `just rust-test -p database_webhooks_outbound --all-features` with
  `SQLX_OFFLINE` unset against a verified, dedicated MacroDB instance.
- `just rust-test -p database_webhooks_core -p database_webhooks_inbound -p database_webhooks_outbound --all-features`

## Related

- `crates/databases/databases/AGENTS.md`; `docs/development/database.md`
