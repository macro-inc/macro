# item_filter_index

Compiles `EntityFilterAst` trees into the `predicate_index` IR that decides
versioned flat Soup eligibility, one compiler per entity kind. It runs in the
browser Soup engine too, so keep it wasm-compatible: no native-only
dependencies.

## Gotchas

- Compile current Soup, CRM, call, and agent-session queries against `soup-flat-v7`; retain older profile names so persisted pre-singleton Status facts never become current evidence.

- `SOUP_FLAT_V*` profile names are stable: never renumber one; a new version
  is a new const added to `vocabulary`.
- `src/test/confinement.rs` proves filters can't reach data outside their
  declared scope; extend it with new compilers.
- Mail All/Inbox require an All Mail preview; Drafts/Sent use their own
  preview membership because a message in junk cannot supply All Mail.
- Inbox windows sort by derived view keys (`SORT_FACT_DERIVATIONS`):
  `mail-inbox-view-ts`, and `mail-important-view-ts` when the tree requires
  importance through `And`. A new rule needs no storage version: Turso
  backfills only the rules a cache has not recorded.
- CRM (`src/crm.rs`) compiles only CRM lists (other partitions pinned empty):
  companies by ID with descending first pages of at least 20, contacts by
  latest interaction only. Company and contact text search stays on the
  network. `VIEWED_UPDATED` compiles only here.
- Agent sessions compile only through `properties::compile_soup` and mirror
  `soup`'s `pg_soup_repo/agent_session.rs`. Only legs that require an owner
  compile; legs naming sessions by id, favorites, property filters and
  ascending sorts stay on the network.
- Agent-session facts hold the GraphQL enum names (`USER`, `LISTED`), not the
  column's snake case. The hidden-session rule (listed only for followers) is
  the server's; change it and this compiler together.
- `STATUS_PROPERTY_DEFINITION_ID` hardcodes `SystemPropertyKey::STATUS_UUID`
  to avoid a native dependency on `system_properties`; a native test locks
  the two together.
- Reject date-property ranges and presence filters as unsupported until the
  projection includes canonical dates; callers must use the server query.

## Checks

- `cargo test -p item-filter-index` (the package name uses hyphens).
