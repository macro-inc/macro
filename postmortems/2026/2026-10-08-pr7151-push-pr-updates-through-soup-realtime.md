---
pr: 7151
title: "fix(github): push PR updates through Soup realtime"
date: 2026-10-08
area: "github"
crates:
  - "authentication_service"
  - "complete_graph"
  - "document_storage_service"
  - "entity_access"
  - "github_pull_requests"
  - "graphql_soup"
  - "macro_event_topics"
  - "soup_realtime"
paths:
  - ".github/kafka-cluster-topics.json"
  - ".github/workspace-dep-closures.json"
  - ".sqlx/query-154a7cdea2cba555530eaee8ffcd5d73916d500e67cb3afc048072d1b76a6951.json"
  - ".sqlx/query-25fc7e8600d28e94dd5cc2a1422863f16730f8c494b8467d1c78a04ddf57d209.json"
  - ".sqlx/query-353955d82b1efe81b5b907607f1fcc440c1fc4d0e5de148cfbc2e9e9b0a5a495.json"
  - ".sqlx/query-87c9c6d9ebaa0590c40c110c7d453c0faa191a341d516b008c794f3179849cff.json"
  - ".sqlx/query-a47ae61afdc43746d37172689c2d7ba6c5a02d90dde6f19aef371ab1d6ef997c.json"
  - ".sqlx/query-bb0a0eadde401cbb1f34fa45b1806392cbbfd0c6cfd2ee247d7748059171d7ee.json"
  - "Cargo.lock"
  - "crates/complete_graph/src/schema/test/soup_patches.rs"
  - "crates/entity_access/src/domain/service.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/foreign_entity_access.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/test.rs"
  - "crates/github_pull_requests/Cargo.toml"
  - "crates/github_pull_requests/src/broker.rs"
  - "crates/github_pull_requests/src/domain.rs"
  - "crates/github_pull_requests/src/domain/events.rs"
  - "crates/github_pull_requests/src/domain/ports.rs"
  - "crates/github_pull_requests/src/domain/service.rs"
  - "crates/github_pull_requests/src/domain/service/test.rs"
  - "crates/github_pull_requests/src/domain/service/test/events.rs"
  - "crates/github_pull_requests/src/lib.rs"
  - "crates/github_pull_requests/src/outbound/pg_github_pull_request_repo/listing.rs"
  - "crates/github_pull_requests/src/outbound/pg_github_pull_request_repo/listing/test.rs"
  - "crates/graphql_soup/src/lib.rs"
  - "crates/graphql_soup/src/loaders.rs"
  - "crates/graphql_soup/src/loaders/test.rs"
  - "crates/macro_event_topics/src/lib.rs"
  - "crates/soup_realtime/Cargo.toml"
  - "crates/soup_realtime/src/domain/ports.rs"
  - "crates/soup_realtime/src/domain/service.rs"
  - "crates/soup_realtime/src/inbound/kafka_consumer.rs"
  - "crates/soup_realtime/src/inbound/kafka_consumer/test.rs"
  - "crates/soup_realtime/src/inbound/kafka_consumer/test/pull_requests.rs"
  - "crates/soup_realtime/src/outbound/agent_sessions.rs"
  - "crates/soup_realtime/src/outbound/mod.rs"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "services/authentication_service/src/server.rs"
  - "services/document_storage_service/src/api/graphql_soup.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: backfilled
---

# fix(github): push PR updates through Soup realtime

[#7151](https://github.com/macro-inc/macro/pull/7151), merged 2026-10-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

GitHub PR metadata changes now flow through Soup realtime, allowing Reviews rows and linked agent sessions to refresh without refetching entire lists.

- Publish committed metadata changes on `macro.github_pull_requests`, then hydrate exact personal/team records with current access checks.
- Expand updates to linked agent sessions while retaining direct PR updates if session lookup retries fail.
- Preserve current sparse metadata merging and refresh every source after a successful retry of a partial refresh.

Validation: 793 tests passed across `github_pull_requests`, `soup_realtime`, `entity_access`, `graphql_soup`, `complete_graph`, and `macro_event_topics` (SQLX_OFFLINE unset; four test threads after the default concurrency caused database setup timeouts). Both authentication and document-storage services type-check with the committed SQLx cache. Consumer-only compilation, `just check`, dependency metadata, and Kafka topic checks pass. Hexagonal boundaries checked: authorization and business policy remain in domain services. Browser verification was not run; this change was verified through backend and GraphQL subscription tests.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
