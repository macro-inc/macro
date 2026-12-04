# document_storage_service

The deployable service (DSS) hosting document and item CRUD, the Soup GraphQL
API (resolvers in `crates/graphql_soup`) and most cross-entity surfaces, plus
mounts for search, calls, CRM, time tracking and Passwords. Domain policy
lives in each mounted crate; DSS only composes. Document content lives in
`crates/collab_surface` and `services/sync_service`.

## Gotchas

- Ordinary Soup reads hit a replica with multi-second lag: read-after-write,
  the calendar feed and CRM-scoped reads (consent, exclusions, member
  revocation) use the primary. A read is never retried on the primary.
- GraphQL refuses programs and every agent-session scope; REST `/items` and
  `/search` hide Macro sign-in emails from programs. A new sharing field must
  join `agent_correlation::context::refuse_sharing`.
- PR detail and Soup reads hydrate sync-owned native stacks from PostgreSQL,
  resolving optional Macro record IDs within the source; never call GitHub to
  populate a stack during a read.
- PostHog gates fail closed (`enable-time-tracking`, `enable-passwords-v1`,
  `enable-programmatic-calls`, `enable-crm-thread-exclusions` on writes); a
  local stack turns time tracking and Passwords on without PostHog. The
  stream kill switch `disable-soup-sync-stream` fails open.
- Passwords: `OPENBAO_ADDRESS`, `PASSWORDS_JWT_ISSUER` and
  `PASSWORDS_JWT_SIGNING_KEY` go together (partial config fails startup);
  values stay in OpenBao, and account or membership deletion never erases
  items. A vault actor is injected only for human sessions
  (`CredentialOrigin::Session`). Agent credential requests check channel access
  via `src/outbound/passwords_channels.rs`; `deliver_credential_requests`
  publishes their outbox to `macro.passwords` every 2 s.
- Agent approvals (`agent_approvals`): `/agent-approvals/agent` takes only an
  agent teammate's own user API key, the card routes at
  `/agent-requests/approvals` only a person's session; agents are admitted via
  `src/outbound/agent_approvals.rs` (`team_agents` admission, current channel
  participants), and `agent_approvals_delivery::run` publishes the outbox to
  `macro.agent_approvals` every 2 s.
- The `x-macro-crm-access` header is a cache hint; it never authorizes.
- Debug builds run 8 MiB worker stacks (`src/main.rs`); raise that rather than
  boxing futures for stack room.
- `connection_gateway`, `delete_document_worker` and `location_check` are
  default features; disabling one locally hides deployed-only bugs.
- Dev's primary shares an 8 GiB instance with every dev service: keep its
  pool limits in `src/db_pools.rs`.
- Folder duplicate/trash/restore/delete run on their own task so a dropped
  request can't stop them partway; realtime nudges follow commits on
  `event_broker_tracker` so shutdown drains them.
- DOCX exports key on part paths and hashes; never reuse document-id-only
  archives. Both `/search` mounts share one `search_lanes` per process.
- A new REST route registers in `src/api/swagger.rs` (query-only schemas
  too), then `bun run gen-api cloud-storage` in `apps/web`.

## Checks

- `cargo test -p document_storage_service` (`SQLX_OFFLINE` unset; MacroDB and
  Redis via `just run_dbs`, DynamoDB via `just ensure::ensure_dynamodb` here).
