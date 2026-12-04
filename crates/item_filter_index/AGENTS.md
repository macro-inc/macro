# item_filter_index

## What it is

Belongs to Search (Soup): compiles `EntityFilterAst` filter trees into the
generic `predicate_index` IR that decides versioned flat Soup eligibility,
one compiler per entity kind. Wasm-compatible (used in the browser soup
engine) — keep it free of native-only dependencies.

## Start here

- `src/lib.rs`: the `SOUP_FLAT_V*` profile constants (stable profile names,
  never renumber an existing one) and the `vocabulary` module.
- `src/document.rs`, `src/mail.rs`, `src/channels.rs`, `src/calls.rs`,
  `src/properties.rs`: compilers that turn `*Literal` AST nodes into
  `PredicateExpr` and `IndexQuery`.
- `src/crm.rs`: CRM-only lists (every other partition pinned empty): visible
  companies by ID, descending first pages of at least 20; visible contacts by
  team and company, by latest interaction first only (the server keeps one
  contact per email, and the web drops the rest from that window). Company and
  contact text search stays on the network: the index does not reproduce the
  listing's name and domain matching. `VIEWED_UPDATED` compiles only here.
- `src/agent_sessions.rs`: the agent-session partition, compiled only by
  `properties::compile_soup` (the older profiles still refuse it). It mirrors
  the server's broad session list in `soup`'s `pg_soup_repo/agent_session.rs`
  (`opted_in`, `names_only_the_nil_id`) from record facts: the filter's
  literals over sessions that are not hidden or whose owner follows them
  (`agent-session-owner-follows`). Only legs that require an owner compile:
  access is implied by a record's arrival, and the app's owner-scoped lists
  are the viewer's own, so another owner's sessions never match them. Legs
  that name sessions by id, favorites, property filters and ascending sorts
  stay on the network.
- `src/test/`: compilation tests, including `confinement.rs` (that filters
  can't reach data outside their declared scope).

## Scope

- Owns: AST → predicate-index compilation and the `soup-flat-v*` profile
  vocabulary.
- Not here: the filter AST itself → `crates/filter_ast`, `crates/item_filters`;
  predicate index execution → `crates/predicate_index`; which fields a given
  profile actually serializes → the soup projection crates
  (`soup_filter_cache_adapter`, `soup_filter_projection`).

## Boundaries

- Depends on: `filter_ast`, `item_filters` (ports only), `predicate-index`.
- Used by: `soup_filter_cache_adapter`, `soup_filter_projection`.

## Recipes

- Add a filterable field for an entity kind: the `*Literal` enum in
  `item_filters` → the matching compiler module here (e.g. `src/document.rs`)
  → its `test.rs`.
- Add a new profile version: a new `SOUP_FLAT_V*` const in `src/lib.rs` →
  add it to `vocabulary` → update the compiling crate(s) that mint it.
- Compile current Soup, CRM, call, and agent-session queries against `soup-flat-v7`; retain older profile names so persisted pre-singleton Status facts never become current evidence.

## Checks

- `cargo test -p item-filter-index`.

## Gotchas

- Mail All/Inbox require an All Mail preview; Drafts/Sent use their own preview
  membership because a message in junk cannot supply All Mail.
- Inbox windows sort by derived view keys (`SORT_FACT_DERIVATIONS`):
  `mail-inbox-view-ts`, and `mail-important-view-ts` when the tree requires
  importance through `And`. A new rule needs no storage version: Turso
  storage backfills only the rules a cache has not recorded.

- Agent-session facts hold the GraphQL enum names (`USER`, `LISTED`), not
  the column's snake case: the projection reads them from GraphQL records.
  The hidden-session rule (listed only for followers) is the server's; change
  the server rule and this compiler together.
- `STATUS_PROPERTY_DEFINITION_ID` hardcodes `SystemPropertyKey::STATUS_UUID`
  to avoid a native dependency on `system_properties` for wasm; a native test
  locks the two values together, so don't drift them independently.
- Reject date-property ranges and presence filters as unsupported until the
  projection includes canonical dates; callers must use the server query.

## Related

- Rules: `.agents/rules/rust/architecture.md`
