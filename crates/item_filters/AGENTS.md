# item_filters

## What it is

Part of Search (Soup): typed filter DTOs for every entity type searchable in
Soup and search, plus the AST layer that expands them into a strict, logically
combinable query form.

## Start here

- `src/lib.rs`: the filter structs (`DocumentFilters`, `EmailFilters`,
  `ChannelFilters`, `CallFilters`, ...), bundled in `EntityFilters`.
- `src/ast.rs` + `src/ast/`: the typed AST literals each filter expands into,
  via `filter_ast`'s `ExpandFrame` / `Expr`.
- `src/ast/tests.rs`: expansion coverage per entity type.

## Scope

- Owns: the filter shape for every Soup entity type, their `IsEmpty` semantics
  (an empty filter imposes no constraint), and AST expansion.
- Not here: the `fef:` query-language parser → `crates/filter_ast`; applying
  filters to a backend and authorizing filter values (such as CRM ownership) →
  the calling service (`email`, `crm`, `soup`, ...).

## Boundaries

- Depends on: `filter_ast`, `document_sub_type`, `notification_state`,
  `model_file_type`, `model_owner`, `macro_user_id`.
- Used by: `graphql_soup`, `databases_sql`, `email`, `channels`, `crm`, `call`,
  `ai_tools`, `search_service`, `item_filter_index` and others. It also builds
  into the browser cache, so keep it wasm-safe.

## Recipes

- Add a field: the struct in `src/lib.rs` → its `IsEmpty` impl (the destructure
  forces it) → the AST literal under `src/ast/` → `src/ast/tests.rs`.
- Add an entity type: struct + `IsEmpty` in `src/lib.rs` → a module under
  `src/ast/` declared in `src/ast.rs` → a field on `EntityFilters` → the
  caller's expansion code.

## Checks

- `cargo test -p item_filters` (`SQLX_OFFLINE` unset).

## Gotchas

- `#![deny(missing_docs)]`: every new public field needs a doc comment.
- Initiatives, agent sessions, databases and forms are opt-in (`include: false`
  by default); asking for specific ids or owners also opts in.
- Email fields only search applies (`view`, `text_matches`, `sent_after`, ...)
  fail list expansion with `ExpandErr::SearchOnlyEmailFilter`; add a new one to
  `search_only_filter`.
- CRM associations serialize company or contact ids or the unit string
  `activity`; the CRM service resolves activity scope.
- DATE presence is a `DateRange` with both bounds open, absence its negation;
  `start` is inclusive and `end` exclusive. Export intervals as
  `PropertyDateFilterRange`, distinct from stored `models_properties::DateRange`.
- DATE evaluation stays in Soup and OpenSearch; call, email and frecency treat
  date literals as false.
- `whole_days_in` is the viewer's zone, set by Soup from the request, not part
  of the filter language; `DueBound` skips it in serde so cursors are unchanged.
  `WholeDayZone` checks only the name's shape: the browser build has no tz
  database.

## Related

- Rules: `.agents/rules/rust/code.md` (missing docs)
