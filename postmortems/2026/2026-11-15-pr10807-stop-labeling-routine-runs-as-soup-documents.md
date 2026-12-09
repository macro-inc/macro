---
pr: 10807
title: "fix(notifications): stop labeling routine runs as Soup documents"
date: 2026-11-15
area: "notifications"
crates:
  - "complete_graph"
  - "graphql_common"
  - "graphql_notification"
  - "graphql_soup"
  - "soup_filter_cache_adapter"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "crates/complete_graph/src/schema.rs"
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/graphql_common/AGENTS.md"
  - "crates/graphql_common/Cargo.toml"
  - "crates/graphql_common/src/entity_type.rs"
  - "crates/graphql_common/src/entity_type/test.rs"
  - "crates/graphql_notification/AGENTS.md"
  - "crates/graphql_notification/src/objects.rs"
  - "crates/graphql_notification/src/subscriptions/test.rs"
  - "crates/graphql_soup/src/objects.rs"
  - "crates/soup_filter_cache_adapter/src/notifications/test/target_type.rs"
  - "static_assets/schema.graphql"
severity: user-facing
source: enriched
---

# fix(notifications): stop labeling routine runs as Soup documents

[#10807](https://github.com/macro-inc/macro/pull/10807), merged 2026-11-15.

## Symptom

Routine run notifications could be labeled as documents and emit repeated ScheduledAction errors.

## Root cause

The deprecated notification type field used the broad `GraphqlSoupEntityType::new` fallback, which logged and returned Document for entity types outside Soup.

## Fix

The legacy notification field reports `OUTSIDE_SOUP` for such targets, and canonical target types remain available. Other conversions use `try_new` and reject unsupported input.

## How it was found

_not recorded_

## Prevention

`graphql_common/src/entity_type/test.rs` and `complete_graph/src/schema/test.rs` cover the outside-Soup type behavior.

## Prior art

None found.
