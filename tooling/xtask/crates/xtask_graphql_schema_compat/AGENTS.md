# xtask_graphql_schema_compat

`cargo x graphql-schema-compat`: the CI guard (the `graphql-schema-compat` job in
`xtask_workflows`' `code_check_cloud_storage.rs`) that stops a GraphQL schema change from
breaking deployed clients (App Store bundles, cached tabs, desktop OTA bundles), which keep
sending old documents for weeks. `src/main.rs` compares the working tree's
`static_assets/schema.graphql` with the schema at `git merge-base <base> HEAD`;
`src/lib.rs` decides what counts as breaking and reads the `Remove after YYYY-MM-DD`
marker that allows a removal once its date passes. See step 8 of
[adding a GraphQL field](../../../../docs/guides/add-graphql-field.md).

## Checks

- `cargo x graphql-schema-compat` (fetch `origin/main` first).

## Gotchas

- Variance is directional: output fields may only narrow (nullable to non-null), inputs may
  only widen. Don't flip `is_assignable_to` arguments.
- Types carry the marker in their description because GraphQL can't deprecate a type;
  descriptions wrap, so the parser collapses whitespace.
