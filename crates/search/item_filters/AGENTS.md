# item_filters

Typed filter DTOs for every entity type in Soup and search (`EntityFilters`),
plus their expansion into `filter_ast` expressions. An empty filter imposes no
constraint (`IsEmpty`). Applying filters and authorizing filter values (such as
CRM ownership) is the calling service's job. It builds into the browser cache,
so keep it wasm-safe.

## Gotchas

- A new field needs its `IsEmpty` arm (the destructure forces it), its AST
  literal under `src/ast/` and a case in `src/ast/tests.rs`;
  `#![deny(missing_docs)]` wants a doc comment on it.
- Initiatives, agent sessions, databases and forms are opt-in (`include: false`
  by default); asking for specific ids or owners also opts in.
- Email fields only search applies (`view`, `text_matches`, `sent_after`, ...)
  fail list expansion with `ExpandErr::SearchOnlyEmailFilter`; add a new one
  to `search_only_filter`.
- CRM associations serialize company or contact ids or the unit string
  `activity`; the CRM service resolves activity scope.
- DATE presence is a `DateRange` with both bounds open, absence its negation;
  `start` is inclusive and `end` exclusive. Export intervals as
  `PropertyDateFilterRange`, distinct from stored `models_properties::DateRange`.
- DATE evaluation stays in Soup and OpenSearch; call, email and frecency treat
  date literals as false.
- `whole_days_in` is the viewer's zone, set by Soup from the request, not part
  of the filter language; `DueBound` skips it in serde so cursors are
  unchanged. `WholeDayZone` checks only the name's shape: the browser build has
  no tz database.
