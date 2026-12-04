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
source: backfilled
---

# fix(notifications): stop labeling routine runs as Soup documents

[#10807](https://github.com/macro-inc/macro/pull/10807), merged 2026-11-15.

## Symptom

_not recorded_

## Root cause

cloud-storage-service logs about 1k `ERROR` lines an hour whose message is `ScheduledAction`, from `GraphqlSoupEntityType::new` in `crates/graphql_common/src/entity_type.rs`. That function logged an error and fell back to `DOCUMENT` for any entity type outside Soup.

Its only caller is the deprecated `GraphqlNotification.entityType` field. Routine runs notify their owner with a `routine_run_finished` notification whose entity is the routine, a scheduled action (`services/agent_harness_service/src/scheduling/routine_run_notifications.rs`). Clients still select `entityType`, including in the realtime `notificationUpdates` subscription. So every routine run logged one error per connected client and reported the routine as a document. In production the errors arrive in pairs on different tasks at the same millisecond, which fits that subscription fan-out. External chat, user and team notifications took the same path.

Soup lists, item hydration and the inbox and work-feed candidate types already exclude scheduled actions; only this field leaked them.

## Fix

`entityType` is non-null and deprecated until 2026-12-01, and `cargo x graphql-schema-compat` rejects making it nullable before then. It now reports a new value instead of a wrong one:

```
target entity      targetEntityType   entityType (deprecated)
document           DOCUMENT           DOCUMENT
scheduled action   SCHEDULED_ACTION   DOCUMENT + ERROR log  ->  OUTSIDE_SOUP
```

Current clients already read `targetEntityType` (`mapGraphqlNotification` in the web client, and the Soup cache adapter prefers it), and the client cache does not validate enum values, so the added value is safe for deployed bundles. `HARNESS` was added to the same enum the same way.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
