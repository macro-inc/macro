# graphql_properties

- Keep `GraphqlTaskDependencyState` flat with canonical task IDs; `load_dependent_tasks` authorizes the root and one hop through the same request loader and visibility budget.

## What it is

Shared infrastructure for features that attach custom properties to entities
(CRM, Initiatives): the GraphQL inbound adapter exposing property object
types, definitions, filter inputs, and the DataLoader-backed entity property
edge.

## Start here

- `src/objects.rs`: `GraphqlProperty`, per-data-type value types
  (`GraphqlStringPropertyValue`, `GraphqlNumberPropertyValue`, ...), and
  `load_entity_properties` — the edge embedded by other object types.
- `src/definitions.rs`: `GraphqlPropertyDefinition`, option values — the schema
  side (what properties exist), as opposed to `objects.rs` (values set on an
  entity). A failed definition listing or tag-set read is logged and answered
  with `catalog_read_error` (generic, coded `INTERNAL`), never the report text.
- `src/tags.rs`: `GraphqlTagSet` and `load_tag_sets` — the viewer's personal
  and team tag sets (TAG-typed definitions whose options are labels); the team
  set is listed whenever the viewer is on a team, with a null definition until
  it is provisioned.
- `src/mutations.rs`: `PropertiesMutationRoot` — setting/clearing a property
  value on an entity. The composed Soup mutation uses the same option-delta
  writer and selects the entire parent through the Soup edge.
  `setEntityProperty.timeZone`, the writer's IANA zone, reaches only the
  start-on-or-before-due rule (`SetPropertyValue::Date.time_zone`); REST
  takes none.
- `src/catalog.rs`: `PropertyCatalogMutationRoot` — creating and deleting
  definitions, adding/updating/deleting their options, and provisioning,
  promoting and merging tags. Each mutation makes the same properties-service
  call as its REST route, with the same team receipt and managed-definition
  guard (`properties::ManagedTeamDefinitions`); refusals carry
  `extensions.code` (`BAD_REQUEST`, `NOT_FOUND`, `CONFLICT`, `FORBIDDEN`,
  `INTERNAL`), and a promotion name conflict is a
  `GraphqlTagPromotionConflict` result, not an error. Deletes answer
  `GraphqlCacheDeletion`, also when the target is already gone, so a queued
  delete sent again after a lost reply settles; an option that lives on under
  another definition the caller can read (its own, its team's or a built-in
  one; a promoted tag keeps its id) is refused `NOT_FOUND` instead, and one
  under a definition it cannot read answers as gone. A conflict names what it collided with in `extensions.reason`
  (`RESERVED_NAME`, `NAME_TAKEN`, `OPTION_VALUE_TAKEN`); `addPropertyOption`
  sent again with its id answers with the option it made.
- `src/loaders.rs`: `EntityPropertiesLoader` batching. The loader's cache is off unless the request turns it on (stream pages).
- `src/task_dependencies.rs`: request-scoped task dependency facts; `setTaskProperty` returns the edited assignment and reciprocal normalized state. Search hydrates at most 500 task IDs per request; realtime uses independent related-task patches, and incomplete mutation effects trigger a scoped repair.
- `SetEntityPropertyInput` accepts `addIds`/`removeIds` for task dependencies; `setTaskProperty` forwards these deltas and returns affected task states without a replacement snapshot. Legacy `value` remains supported.
- Task mutations retain actual reciprocal IDs from the committed domain outcome; pre/post reads alone miss concurrently removed neighbors.
- Dispatch Blocking writes through `set_task_blocking_with_effects` with a primary View receipt; keep Blocked by and all ordinary setters Edit-only and leave changed-endpoint authorization in the properties domain.
- Pass blocker view receipts to the properties domain's `visible_state` projection; preserve aggregate `isBlocked` and opaque membership while redacting individual inaccessible-blocker facts.
- Share at most 1000 blocker visibility checks and one five-second read deadline across the request's loader batches; unverified blockers retain canonical aggregate state but expose no individual facts. Never expose a hidden-open subgroup flag.
- Map wrapped `PropertiesErr::DependencyContended` to `DEPENDENCY_BUSY` with `retryable: true`; map typed cycle, self-reference, and endpoint denial to `DEPENDENCY_CYCLE`, `DEPENDENCY_SELF_REFERENCE`, and `DEPENDENCY_FORBIDDEN`. The web queue retries idempotent `SetTaskProperty` twice.
- Map `PropertiesErr::TaskCompletionBlocked` through wrapped report contexts for task, generic property, option, and catalog writes; include `TASK_BLOCKED` and the task ID when available, never classify display text. Keep catalog contention on the shared retryable `DEPENDENCY_BUSY` mapping.

## Scope

- Owns: GraphQL types/resolvers for property definitions, options, tag sets
  and values, and the GraphQL writes to each.
- Not here: property storage, the catalog rules themselves, and filter
  evaluation → `crates/properties`, `crates/models_properties`.

## Boundaries

- Depends on: `properties` (its service trait and domain models, never its
  adapters), `models_properties`, `entity_access`,
  `graphql_common` (re-exports its filter-expr types).
- Used by: `complete_graph`, `graphql_initiative`, `graphql_crm`.

## Recipes

- Add a property data type's GraphQL value: `src/objects.rs` (value type) →
  `src/definitions.rs` (option/definition shape if selectable) →
  `src/mutations.rs` (`GraphqlSetPropertyValue` variant).
- Add a field to property definitions: `src/definitions.rs` →
  `load_property_definitions`.
- Add a catalog write: a `PropertyCatalogWriter` method with a refusing
  default → its `PropertiesEntityPropertyWriter` impl calling the same service
  method as the REST handler (with its guard) → a field on
  `PropertyCatalogMutationRoot` → `src/catalog/test.rs`.

## Checks

- `cargo test -p graphql_properties` (`SQLX_OFFLINE` unset).
- `cargo test -p complete_graph` for the SDL contract after a schema change
  (needs a live database: `DATABASE_URL` set, `SQLX_OFFLINE` unset), then
  regenerate `static_assets/schema.graphql`.

## Related

- Rules: `.agents/rules/rust/architecture.md`
