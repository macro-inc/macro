# agent_correlation

## What it is

Attributes work to the code-mode invocation (agent session) or routine run
that caused it. A code-mode correlation is durable and validated against its
session; a routine id is a signed Macro API token claim (`routine_id`).
Neither grants access or changes the acting user. A correlation may carry a
`SessionScope`, also signed into the credential as `agent_scope`, so every
service that accepts it refuses requests outside the scope (403) in code, not
in the prompt.

## Start here

- `src/scope.rs`: the scopes (`generation`, `no_send`, `dry_run`) and the
  request lists they use (`POST_READS`, `SENDS`, `ANY_WRITE`).
- `src/context.rs`: async `Attribution` (correlation, routine, verb, session,
  scope), `capture`, `as_program`, `may_share` and `refuse_sharing`.
- `src/inbound.rs`: the signed-claim extractor, `propagate`,
  `enforce_signed_scope` and `refuse_signed_scopes`.
- `src/domain.rs`: repository contract and agent-binding validation.
- `src/verb.rs`: the closed SDK display-verb vocabulary.
- `src/outbound.rs`: invocation mappings and session-agent lookup on the
  primary.

## Boundaries

- Owns `agent_correlations`; reads the session's bound agent for validation.
- Depends on `macro_auth` only for the HTTP adapter.
- Used by code-mode credential minting, HTTP services and the event broker.

## Recipes

- A new POST read or session tool route updates the lists in `src/scope.rs`;
  the harness's SDK catalog tests
  (`the_generation_scope_matches_the_sdk_catalog`,
  `the_dry_run_scope_is_every_sdk_read_and_no_write`, and the `no_send` send
  and work tests) fail until it does.
- A new sharing field or edit route that isn't an access grant calls
  `refuse_sharing`; grants are already checked by
  `entity_access_db_utils::scoped_grants`.

## Checks

- `cargo test -p agent_correlation --all-features`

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
- Credentials are not a scope's to decide: a token signing `agent_scope` is
  `ScopedMacroApiJwt`, which `AccountHolderOrInternal` refuses.
- The request is held to every scope any verified token signs; tokens of
  different users are 400 `conflicting_credentials`.
- `propagate` answers a recorded sharing refusal with 403 `SharingRefused`
  whatever error the handler mapped it to.
- `current_routine()` feeds `macro_event_broker::Event.routine_id` and
  `by_program()` marks label events `automated`, so programs' writes start no
  routines.
- Never check session state: accepted work can finish after a session ends.

## Related

- [Agent activity correlation](../../docs/architecture/agent-activity-correlation.md)
- `crates/macro_authorization/AGENTS.md`
