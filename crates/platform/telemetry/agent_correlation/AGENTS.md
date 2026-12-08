# agent_correlation

Attributes work to the code-mode invocation (agent session) or routine run
that caused it. A correlation is validated against its session; a routine id
is a signed Macro API token claim (`routine_id`). Neither grants access or
changes the acting user. A signed `agent_scope` (`SessionScope`: `generation`,
`no_send`, `dry_run`, a page's `artifact_view`/`artifact_use`; lists in
`agent_attribution`) makes every service refuse requests outside it (403) in code, not in the prompt. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- Never read a correlation or routine from an unsigned header or use them as
  authority. Read `x-macro-sdk-verb` only after signed correlation
  validation; a verb never outlives its correlation.
- `scope` sets only a correlation and clears any routine; use
  `scope_attribution` to carry both. A bare `tokio::spawn` drops both: wrap
  request work in `capture`.
- Match scopes against the request path alone, under one gateway prefix
  (`SERVICE_PREFIXES`) and one API version; never by suffix (`/web/search`
  is a write).
- Every scope, and an unknown one, is refused `ANY_WRITE` paths (DSS GraphQL);
  `no_scope_reaches_graphql_where_it_is_mounted` follows the router's mount.
  An unknown scope name allows only reads, and no scope may share.
- A new POST read or session tool route updates the lists in `src/scope.rs`;
  the harness's SDK catalog tests fail until it does.
- Mail snapshots share content and recording resume captures others; neither fits NoSend. Expectations are local writes, not POST reads.
- A new sharing field or edit route that isn't an access grant calls
  `refuse_sharing`; grants are checked by
  `entity_access_db_utils::scoped_grants`.
- A new delete route updates `PERMANENT_DELETES` or the harness's reviewed
  list. A page's token with no scope reads only (`pattern-scoped-jwt`).
- A token signing `agent_scope` or `artifact_id` is `ScopedMacroApiJwt`, which
  `AccountHolderOrInternal` refuses. The request is held to every scope any
  verified token signs; tokens of different users are 400
  `conflicting_credentials`.
- `propagate` answers a recorded sharing refusal with 403 `SharingRefused`
  whatever error the handler mapped it to.
- `current_routine()` feeds `macro_event_broker::Event.routine_id` and
  `by_program()` (agent, routine or page) marks label events `automated`, so
  a routine's writes never start it again and programs' writes count against
  routines' automated run budget.
- A signed `routine_cascade` claim becomes `Attribution.cascade`
  (`current_cascade()`), stamped on `Event.cascade`; a malformed one is
  dropped. Consumers that republish restore it with `scope_event`, never
  `scope` (which clears routine and cascade).
- Never check session state: accepted work can finish after a session ends.

## Checks

- `cargo test -p agent_correlation_core -p agent_correlation_inbound -p agent_correlation_outbound --all-features`

Design: [agent activity correlation](../../../../docs/architecture/agent-activity-correlation.md).
