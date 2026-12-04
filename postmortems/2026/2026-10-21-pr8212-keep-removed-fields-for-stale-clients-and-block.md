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
source: backfilled
---

# fix(graphql): keep removed fields for stale clients and block breaking schema changes

[#8212](https://github.com/macro-inc/macro/pull/8212), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

Deployed clients keep sending the GraphQL documents they were built with: the bundle embedded in each App Store build (until the bundle updater replaces it), cached web tabs, and desktop OTA bundles. GraphQL rejects a whole document that names a type or field the server no longer has. When #7536 removed reminders and #7193 removed `GraphqlSoupInitiative.descriptionDocumentId`, every Soup document from those clients failed validation. Soup, Inbox, Mail, Channels, and Calendar showed "Try again", even on fresh iOS installs.

Validating the documents of `v2026.9.30.0` and the commit before the reminder removal against main's schema reproduces it:

- `Unknown type "GraphqlSoupReminder"` (shared Soup fragment)
- `Cannot query field "descriptionDocumentId" on type "GraphqlSoupInitiative"`
- `reminderFilter`, sent in Soup variables, fails the same way

Nothing stopped a PR from making this kind of change.

## Fix

```
PR schema.graphql ──┐
                    ├─ cargo x graphql-schema-compat ──> fail: removed / narrowed / required
merge-base schema ──┘        (Remove after YYYY-MM-DD, date passed -> allowed)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/complete_graph/src/sdl_test.rs`

## Prior art

_not recorded_
