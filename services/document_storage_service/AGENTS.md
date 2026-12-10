# document_storage_service

DSS composes document/item CRUD and cross-entity APIs; domains own policy.
Soup: `crates/graphql/graphql_soup`. Content: `crates/documents/collab_surface`, `services/sync_service`.

## Gotchas
- Dispatch [artifact](../../crates/documents/artifacts/AGENTS.md) hosts before auth and CORS.
- Clone the dependency repository into request loaders, not new pools; clean
  properties before deletion to preserve subtype metadata on retries.
- Ordinary Soup reads hit a lagging replica; read-after-write, calendar feed
  and CRM-scoped reads (consent, exclusions, member revocation) use the primary.
  Never retry a replica read on the primary.
- GraphQL refuses programs and every agent-session scope; REST `/items` and
  `/search` hide Macro sign-in emails from programs. A new sharing field must
  join `agent_correlation::context::refuse_sharing`.
- PR detail and Soup reads hydrate sync-owned native stacks from PostgreSQL,
  resolving optional Macro record IDs within the source; never call GitHub to
  populate a stack during a read.
- PostHog fails closed: `enable-time-tracking`, `enable-passwords-v1`,
  `enable-programmatic-calls`, `enable-crm-thread-exclusions`,
  `enable-crm-phone-numbers` writes. Local stacks enable time tracking and
  Passwords; `disable-soup-sync-stream` fails open.
  Read `enable-soup-source-items` only at startup.
- Passwords: `OPENBAO_ADDRESS`, `PASSWORDS_JWT_ISSUER` and
  `PASSWORDS_JWT_KMS_KEY_ID` go together (partial config fails startup).
  OpenBao values outlive accounts and memberships.
  Vault actors need `CredentialOrigin::Session` from a human.
  `src/outbound/passwords_channels.rs` checks agent channel access.
  `deliver_credential_requests` drains to `macro.passwords` every 2 s.
  [Local upgrade](../../infra/local/openbao/README.md#retained-volume-rsa-to-es256-upgrade)
- `/agent-approvals/agent` takes only an agent's API key; card routes a session.
- `x-macro-crm-access` hints cache state; it never authorizes.
- Debug worker stacks are 8 MiB (`src/main.rs`); increase stack size rather
  than boxing futures for room.
- `connection_gateway`, `delete_document_worker` and `location_check` are
  default features; keep them enabled locally.
- Keep dev primary pool limits in `src/db_pools.rs` (8 GiB shared).
- Folder duplicate/trash/restore/delete run on their own task so a dropped
  request can't stop them partway; realtime nudges follow commits on
  `event_broker_tracker` so shutdown drains them.
- DOCX exports key on part hashes; live exports key on room version and
  `DOCX_EXPORT_REVISION` (bump for new save output). Never reuse id-only
  archives. `/search` & gRPC (`rpc.rs`, :8447) share `search_lanes`.
- A new REST route registers in `src/api/swagger.rs` (query-only schemas
  too), then `bun run gen-api cloud-storage` in `apps/web`.

## Checks
- `cargo test -p document_storage_service` (`SQLX_OFFLINE` unset; MacroDB and
  Redis via `just run_dbs`, DynamoDB via `just ensure::ensure_dynamodb` here).
