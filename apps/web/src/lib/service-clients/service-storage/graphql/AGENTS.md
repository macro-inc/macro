# Service storage GraphQL operations

Authored operations live here; `generated/graphql.ts` holds the generated
types and documents.

## Task dependencies

- Keep `TaskDependencyStateFields` flat and preserve canonical
  `GraphqlTaskDependencyState` task IDs.
- Select one-hop `dependentTasks` and `blockerTasks` on `GraphqlSoupDocument`,
  not on dependency states. `EntityProperties` selects them with the task's
  state and is the only dependency read on open; don't add a second operation
  selecting `taskDependencies` for an open task.

## Gotchas

- The schema rejects operations deeper than 32 (`limit_depth` in
  `crates/graphql/complete_graph/src/schema.rs`).

## Checks

- Regenerate SDL from the repository root:
  `cargo run -p complete_graph --bin graphql_schema -- static_assets/schema.graphql`.
- Regenerate types from `apps/web`: `bun run gen-graphql` (codegen plus the
  cache entity-resolver schema).
