# graphql_properties

GraphQL adapter for custom entity properties (CRM, Initiatives): values,
definitions, options, tag sets, filter inputs and the DataLoader-backed
entity property edge. Storage and catalog rules live in `crates/databases/properties`;
depend on its service trait and models, never its adapters.

## Gotchas

- Keep value unions; expose nullable `status { category }` on `GraphqlPropertyOption`, not values.
- Keep `GraphqlTaskDependencyState` flat with canonical task IDs; `load_dependent_tasks` authorizes the root and one hop through the request loader.
- `src/task_dependencies.rs` holds request-scoped dependency facts; `setTaskProperty` returns the edited assignment and reciprocal normalized states.
- Forward `SetEntityPropertyInput.addIds`/`removeIds` as deltas while retaining legacy `value`; use transactional reciprocal IDs rather than pre/post reads.
- Blocking writes use `set_task_blocking_with_effects` with a primary View receipt; Blocked by and ordinary setters retain Edit checks.
- Project individual blocker facts only with View receipts; preserve aggregate `isBlocked` without exposing inaccessible blockers.
- Map wrapped dependency errors to `DEPENDENCY_BUSY` (retryable), `DEPENDENCY_FORBIDDEN`, `TASK_BLOCKED`, or `DEPENDENCY_OPTION_DELTA_UNSUPPORTED`; never classify display text.

- Catalog mutations (`src/catalog.rs`) call the same properties-domain method
  as REST, with the same team receipt and managed-definition policy. Add writes
  through `PropertyCatalogWriter`, whose defaults refuse them.
- Catalog and entity-property refusals carry their own message, never report
  locations or spans; `extensions.code` is `BAD_REQUEST`, `NOT_FOUND`, `CONFLICT`,
  `FORBIDDEN` or `INTERNAL`. Conflicts name their cause in `extensions.reason`
  (`RESERVED_NAME`, `NAME_TAKEN`, `OPTION_VALUE_TAKEN`).
  A promotion name conflict is a `GraphqlTagPromotionConflict` result, not
  an error.
- Deletes answer `GraphqlCacheDeletion` even when the target is already gone,
  so a queued delete resent after a lost reply settles. An option that lives
  on under another definition the caller can read (a promoted tag keeps its
  id) is refused `NOT_FOUND`; one under a definition it can't read answers as
  gone.
- `addPropertyOption` resent with its id answers with the option it made.
- A failed definition listing or tag-set read is logged and answered with
  `catalog_read_error` (coded `INTERNAL`), never the report text.
- The team tag set is listed whenever the viewer is on a team, with a null
  definition until it is provisioned.
- `setEntityProperty.timeZone` reaches only the start-on-or-before-due rule
  (`SetPropertyValue::Date.time_zone`); REST takes none.
- `EntityPropertiesLoader`'s cache is off unless the request turns it on
  (stream pages).

## Checks

- `cargo test -p complete_graph` for the SDL contract after a schema change
  (`DATABASE_URL` set, `SQLX_OFFLINE` unset), then regenerate
  `static_assets/schema.graphql`.
