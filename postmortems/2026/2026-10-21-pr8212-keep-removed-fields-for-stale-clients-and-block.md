---
pr: 8212
title: "fix(graphql): keep removed fields for stale clients and block breaking schema changes"
date: 2026-10-21
area: "graphql"
crates:
  - "cache-core"
  - "client"
  - "complete_graph"
  - "graphql_soup"
  - "graphql_soup_filter_input"
  - "web"
paths:
  - ".config/hakari.toml"
  - ".github/workflows/code_check_cloud_storage.yml"
  - ".github/workspace-dep-closures.json"
  - "Cargo.lock"
  - "apps/web/src/lib/graphql-cache/generated/entity-resolver-schema.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "crates/client/cache-core/src/meta/test.rs"
  - "crates/complete_graph/AGENTS.md"
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/complete_graph/src/schema/test/stale_client.rs"
  - "crates/complete_graph/src/sdl_test.rs"
  - "crates/graphql_soup/src/lib.rs"
  - "crates/graphql_soup/src/objects.rs"
  - "crates/graphql_soup/src/objects/reminder.rs"
  - "crates/graphql_soup_filter_input/src/lib.rs"
  - "crates/graphql_soup_filter_input/src/reminder.rs"
  - "docs/guides/add-graphql-field.md"
  - "static_assets/schema.graphql"
  - "tooling/just/check.just"
  - "tooling/xtask/crates/xtask_graphql_schema_compat/AGENTS.md"
  - "tooling/xtask/crates/xtask_graphql_schema_compat/CLAUDE.md"
  - "tooling/xtask/crates/xtask_graphql_schema_compat/Cargo.toml"
  - "tooling/xtask/crates/xtask_graphql_schema_compat/src/lib.rs"
  - "tooling/xtask/crates/xtask_graphql_schema_compat/src/main.rs"
  - "tooling/xtask/crates/xtask_graphql_schema_compat/src/test.rs"
  - "tooling/xtask/crates/xtask_local/src/main.rs"
  - "tooling/xtask/crates/xtask_nextest_filter/determinator.toml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/code_check_cloud_storage.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/code_check_cloud_storage/test.rs"
  - "tooling/xtask/src/main.rs"
severity: user-facing
source: enriched
---

# fix(graphql): keep removed fields for stale clients and block breaking schema changes

[#8212](https://github.com/macro-inc/macro/pull/8212), merged 2026-10-21.

## Symptom

Older app bundles showed “Try again” in views backed by Soup because their GraphQL documents failed validation.

## Root cause

The server removed fields and types still named in deployed clients' shared query documents and variables.

## Fix

Restore deprecated compatibility definitions for reminders and the initiative description field. Add a schema compatibility command and CI check for breaking changes before their documented removal dates.

## How it was found

Validation of older release documents against the new schema showed unknown-type and unknown-field errors.

## Prevention

Add stale query execution coverage in `crates/complete_graph/src/schema/test/stale_client.rs` and compatibility rules in `xtask_graphql_schema_compat/src/test.rs`.

## Prior art

- [#7536](https://github.com/macro-inc/macro/pull/7536): removed the reminder definitions older documents still referenced.
