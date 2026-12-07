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
source: enriched
---

# fix(projects): trace project reads in the request, without user ids

[#10602](https://github.com/macro-inc/macro/pull/10602), merged 2026-11-13.

## Symptom

Project request traces omitted much of the read work, and instrumentation could record viewer identifiers containing email addresses.

## Root cause

The initiative DataLoader used bare `tokio::spawn`, dropping the request span. Automatic argument recording captured viewer IDs on read and access spans.

## Fix

DataLoader batches inherit the request span, and project and access spans record size and work counts while skipping identifying inputs. `complete_graph/src/edges.rs` applies the same spawn pattern.

## How it was found

Synthetic local traces showed the missing request work.

## Prevention

The `rust-dataloader-batch-in-request-span` ast-grep rule guards span inheritance. `crates/entity_access/src/domain/service/test/telemetry.rs` and `outbound/pg_access_repo/test/telemetry.rs` test access telemetry.

## Prior art

None found.
