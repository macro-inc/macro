# agent_permissions

Per-person agent permission policies: which hand-written SDK methods an
agent's code may call (allow / ask / deny). The model is in `core/src/model.rs`,
resolution and tighten-only in `core/src/resolve.rs`. The HTTP API is
`inbound/`, the Postgres store and the SDK catalog `outbound/`.

## Scope

- Owns: the `agent_permission_*` tables, resolution, tighten-only, sharing
  policies between agents, the `/agent-permissions` HTTP API (mounted on
  `document_storage_service`, beside the agents routes).
- Not here: the execution gate and approval cards (`agent_harness_service`
  calls `AgentPermissions` in-process); the method catalog (`crates/ai/code_mode/sdk_catalog`'s
  kind table, adapted by `agent_permissions_outbound::sdk_catalog`).

## Checks

- `cargo test -p agent_permissions_core -p agent_permissions_inbound -p
  agent_permissions_outbound` (`SQLX_OFFLINE` unset; the `pg` tests need a
  migrated MacroDB).
- After deploying a DSS layering change: the [smoke check](../../../../docs/runbooks/agent-permissions.md).

## Gotchas

- Every store call takes the person: rows are per user (`user_id`), and the
  composite key on `agent_permission_agent_policy` keeps an agent off another
  person's policy. Someone else's policy id answers 404, never 403.
- The routes answer only signed-in callers with `enable-agent-permissions` on
  (`outbound::flag`). DSS's `split_app` serves anyone else its router without
  them, docs merged into each side (merged around the split, unknown paths
  gain CORS headers). No kind table at startup: the routes answer 503.
- `resolve` never writes: an agent with no row resolves to `FALLBACK_STATE`.
  Reading an agent's policy (`agent_policy`) or an agent tightening makes the
  empty policy lazily.
- A credential that isn't a person's own session is `SetBy::Agent` and may
  only tighten, judged against the target's effective state (an `ask` on a
  method under a `deny` kind loosens). Agents can't clear or choose policies.
- "Own policy" copies the shared one (switching loosens nothing); following
  repoints by reference and deletes the left policy if nothing else uses it.
- Macro has two bot ids; `MACRO_AI_BOT_ID` resolves through
  `MACRO_NEW_BOT_ID`'s row.
- `agent_permissions_inbound::handle_check` (mounted on DSS's `/documents`) refuses a
  permission-gated run's request through a `Document`/`Task`/`Spreadsheet`
  handle whose class isn't the document's real type (GRAMMAR Q4; switch
  `agent_permissions_core::handle::HANDLE_TYPE_POLICY`). It trusts only the signed
  `permission_gated` claim, never the handle header alone.
- Targets are stored as `(target_type, target)` text keyed on catalog names:
  an SDK rename orphans a method entry, and the renamed method falls back to
  its entity × kind and kind entries (what to do instead is open).
