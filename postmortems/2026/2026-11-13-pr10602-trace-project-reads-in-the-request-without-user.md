---
pr: 10602
title: "fix(projects): trace project reads in the request, without user ids"
date: 2026-11-13
area: "projects"
crates:
  - "complete_graph"
  - "crm"
  - "entity_access"
  - "favorites"
  - "frecency"
  - "github_pull_requests"
  - "graphql_activity"
  - "graphql_crm"
  - "graphql_email"
  - "graphql_favorite"
  - "graphql_initiative"
  - "graphql_notification"
  - "graphql_permission"
  - "graphql_soup"
  - "initiative"
  - "notification"
  - "properties"
  - "soup"
paths:
  - ".agents/rules/observability.md"
  - "Cargo.lock"
  - "crates/complete_graph/src/edges.rs"
  - "crates/crm/src/domain/service.rs"
  - "crates/crm/src/outbound/companies_repo.rs"
  - "crates/entity_access/AGENTS.md"
  - "crates/entity_access/Cargo.toml"
  - "crates/entity_access/src/domain.rs"
  - "crates/entity_access/src/domain/explain.rs"
  - "crates/entity_access/src/domain/service.rs"
  - "crates/entity_access/src/domain/service/test.rs"
  - "crates/entity_access/src/domain/service/test/telemetry.rs"
  - "crates/entity_access/src/domain/telemetry.rs"
  - "crates/entity_access/src/domain/telemetry/test.rs"
  - "crates/entity_access/src/inbound/axum_extractors/agent_session.rs"
  - "crates/entity_access/src/outbound/pg_access_repo.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/channel_membership.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/channel_role.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/crm_company_access.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/crm_contact_access.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/document_access.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/team_access.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/thread_access.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/test.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/test/telemetry.rs"
  - "crates/entity_access/src/outbound/pg_explain_access_repo.rs"
  - "crates/favorites/src/domain/service.rs"
  - "crates/favorites/src/outbound/pg_favorites_repo.rs"
  - "crates/frecency/src/outbound/postgres.rs"
  - "crates/github_pull_requests/src/domain/service.rs"
  - "crates/github_pull_requests/src/outbound/pg_github_pull_request_repo/listing.rs"
  - "crates/graphql_activity/src/loaders.rs"
  - "crates/graphql_crm/src/loaders.rs"
  - "crates/graphql_email/src/focus.rs"
  - "crates/graphql_favorite/src/loaders.rs"
  - "crates/graphql_initiative/AGENTS.md"
  - "crates/graphql_initiative/Cargo.toml"
  - "crates/graphql_initiative/src/loaders.rs"
  - "crates/graphql_initiative/src/test.rs"
  - "crates/graphql_initiative/src/test/telemetry.rs"
  - "crates/graphql_notification/src/loaders.rs"
  - "crates/graphql_permission/Cargo.toml"
  - "crates/graphql_permission/src/permission.rs"
  - "crates/graphql_soup/src/loaders.rs"
  - "crates/initiative/Cargo.toml"
  - "crates/initiative/src/domain/service.rs"
  - "crates/initiative/src/domain/service/test.rs"
  - "crates/initiative/src/domain/service/test/telemetry.rs"
  - "crates/initiative/src/outbound/pg_initiative_repo.rs"
  - "crates/notification/src/domain/service/ingress.rs"
  - "crates/properties/src/domain/service_impl.rs"
  - "crates/properties/src/inbound/axum_router/definitions.rs"
  - "crates/properties/src/outbound/properties_pg_repo.rs"
  - "crates/properties/src/outbound/property_definition_queries.rs"
  - "crates/soup/src/domain/service.rs"
  - "crates/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs"
  - "deny.toml"
  - "docs/guides/add-graphql-field.md"
  - "rules/ast-grep-tests/__snapshots__/rust-dataloader-batch-in-request-span-snapshot.yml"
  - "rules/ast-grep-tests/rust-dataloader-batch-in-request-span-test.yml"
  - "rules/ast-grep/rust-dataloader-batch-in-request-span.yml"
severity: user-facing
source: backfilled
---

# fix(projects): trace project reads in the request, without user ids

[#10602](https://github.com/macro-inc/macro/pull/10602), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

The Projects list (`ProjectSoup`) and a project page (`Initiative`) spend most of their time reading projects, but their traces don't show it. The GraphQL initiative DataLoader spawns each batch on a bare `tokio::spawn`, so `InitiativeService::read` and every access check under it start a new root trace with no parent. Nothing on the read says how big the project was or how many source ids the viewer's access checks bound. The same spans also record the viewer's user id, which is an email: `#[tracing::instrument]` records every argument it doesn't skip, and a `MacroUserId` prints as `macro|<email>`.

Measured on a local stack with synthetic data, release builds of `document_storage_service`, base vs this branch (proof page: https://claude.ai/artifact/1P4mqRZU4yjFndecCdibmu):

| | before | after |
| --- | --- | --- |
| Request work exported as separate root traces in one probe run | 4,885 | 0 |
| `Initiative` traces that contain the project read | 0 of 27 | 27 of 27 |
| Span attributes holding a user id in the `ProjectSoup` and `Initiative` request traces | 2,597 | 0 |
| The same in the property-definitions requests the page also sends | 360 | 60, all on one success log that the last commit removes (not re-measured) |
| Response bodies, 2 personas × 2 requests × 3 pairs | | 11 of 12 identical; the other differs only in one item's frecency score |

SQL statements per request don't change. Server medians move both ways between back-to-back pairs, with the SQL time, on a shared machine; no pair shows the branch consistently slower.

## Fix

```
Before: the request's trace                 and a separate root trace for each loader batch
http.request                                read
└─ graphql.execute                          ├─ get_detail, project_task_ids
   ├─ get_user_soup_with_projection         └─ generate_entity_access_receipt ×81   user_id=macro|…
   └─ get_properties …                         └─ get_entity_permission             user_id=macro|…
                                                  └─ get_document_access            user_id=macro|…

After: one trace
http.request
└─ graphql.execute
   ├─ get_user_soup_with_projection
   ├─ graphql_initiative.load                     initiative_count=1
   │  ├─ generate_entity_access_receipt
   │  └─ initiative.read                          initiative_id, task_count=81, visible_task_count=81, source_id_count=3
   │     ├─ get_detail, project_task_ids
   │     └─ generate_entity_access_receipt ×81
   │        └─ get_entity_permission
   │           └─ get_document_access             source_id_count=3
   └─ get_properties …
```

Each spawner now runs the batch in the span of the field that started it, `|batch| tokio::spawn(batch.in_current_span())`. `initiative.read` gets the viewer's source-id count from the access checks it makes through a task-local (`entity_access::domain::telemetry`), so the count is read once, from the same cached source-id query the checks already run.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rules/ast-grep-tests/rust-dataloader-batch-in-request-span-test.yml`

## Prior art

_not recorded_
