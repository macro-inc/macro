---
pr: 6376
title: "fix(agent): index agents in search"
date: 2026-09-14
area: "agent"
crates:
  - "agent_fold"
  - "agent_session"
  - "opensearch_client"
  - "search_processing_service"
  - "src"
paths:
  - ".github/workspace-dep-closures.json"
  - ".sqlx/query-b23b0d4c6d6dd5782fd789eeab824fc417b8594a2d8d721fb2127f232e31c9b2.json"
  - ".sqlx/query-cda7bd1c8001e386048e00031ccc28b2517b4ee95134aeac2f66aeeedddcd7f7.json"
  - "Cargo.lock"
  - "crates/agent_fold/src/domain/model.rs"
  - "crates/agent_fold/src/domain/model/search.rs"
  - "crates/agent_fold/src/domain/model/search/test.rs"
  - "crates/agent_session/src/domain/search.rs"
  - "crates/agent_session/src/domain/search/indexing.rs"
  - "crates/agent_session/src/outbound/postgres/search.rs"
  - "crates/agent_session/src/outbound/postgres/test/search.rs"
  - "crates/agent_session/src/testing.rs"
  - "crates/agent_session/src/testing/test.rs"
  - "crates/opensearch_client/src/agent_session.rs"
  - "crates/opensearch_client/src/agent_session/test.rs"
  - "crates/opensearch_client/src/delete/agent_session.rs"
  - "crates/opensearch_client/src/delete/mod.rs"
  - "crates/opensearch_client/src/lib.rs"
  - "crates/opensearch_client/src/upsert.rs"
  - "crates/opensearch_client/src/upsert/agent_session.rs"
  - "crates/opensearch_client/src/upsert/agent_session/test.rs"
  - "services/search_processing_service/Cargo.toml"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/api/context.rs"
  - "services/search_processing_service/src/api/internal/backfill.rs"
  - "services/search_processing_service/src/domain/agent_session_index.rs"
  - "services/search_processing_service/src/domain/agent_session_index/test.rs"
  - "services/search_processing_service/src/domain/mod.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/agent_session.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/context.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
  - "services/search_processing_service/src/main.rs"
  - "services/search_processing_service/src/outbound/agent_session_search.rs"
  - "services/search_processing_service/src/outbound/mod.rs"
severity: user-facing
source: enriched
---

# fix(agent): index agents in search

[#6376](https://github.com/macro-inc/macro/pull/6376), merged 2026-09-14.

## Symptom

Agent session transcript content was absent from search.

## Root cause

_not recorded_

## Fix

`agent_fold/src/domain/model/search.rs` derives searchable text from the same folded messages used by the transcript. The agent session search modules wire that representation into indexing.

## How it was found

_not recorded_

## Prevention

`crates/agent_fold/src/domain/model/search/test.rs` checks render order and nested parts in the extracted text.

## Prior art

None found.
