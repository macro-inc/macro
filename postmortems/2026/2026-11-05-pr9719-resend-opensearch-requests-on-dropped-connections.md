---
pr: 9719
title: "fix(search-processing): resend OpenSearch requests on dropped connections (alert 701)"
date: 2026-11-05
area: "search-processing"
crates:
  - "opensearch_client"
  - "search_processing_service"
  - "workspace-hack"
paths:
  - "Cargo.lock"
  - "Cargo.toml"
  - "crates/opensearch_client/AGENTS.md"
  - "crates/opensearch_client/Cargo.toml"
  - "crates/opensearch_client/src/agent_session.rs"
  - "crates/opensearch_client/src/calendar_event.rs"
  - "crates/opensearch_client/src/call_record.rs"
  - "crates/opensearch_client/src/channel_message.rs"
  - "crates/opensearch_client/src/chat.rs"
  - "crates/opensearch_client/src/delete/calendar_event.rs"
  - "crates/opensearch_client/src/delete/project.rs"
  - "crates/opensearch_client/src/document.rs"
  - "crates/opensearch_client/src/email.rs"
  - "crates/opensearch_client/src/error.rs"
  - "crates/opensearch_client/src/lib.rs"
  - "crates/opensearch_client/src/project.rs"
  - "crates/opensearch_client/src/retry.rs"
  - "crates/opensearch_client/src/retry/test.rs"
  - "crates/opensearch_client/src/search/channels.rs"
  - "crates/opensearch_client/src/search/unified.rs"
  - "crates/opensearch_client/src/unified.rs"
  - "crates/opensearch_client/src/upsert/agent_session/test.rs"
  - "crates/opensearch_client/src/upsert/calendar_event.rs"
  - "crates/opensearch_client/src/upsert/call_record.rs"
  - "crates/opensearch_client/src/upsert/document.rs"
  - "crates/opensearch_client/src/upsert/email.rs"
  - "crates/opensearch_client/src/upsert/project.rs"
  - "crates/workspace-hack/Cargo.toml"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/inbound/kafka_consumer/agent_session.rs"
severity: user-facing
source: enriched
---

# fix(search-processing): resend OpenSearch requests on dropped connections (alert 701)

[#9719](https://github.com/macro-inc/macro/pull/9719), merged 2026-11-05.

## Symptom

Intermittent OpenSearch failures interrupted agent-session and email indexing and triggered an elevated Internal-span alert.

## Root cause

The client multiplexed requests over HTTP/2, and a recycled connection could affect all in-flight requests. It lacked transport resend handling and reported failed intermediate attempts as error spans.

## Fix

Wrap eligible requests with `resend_on_lost_connection`, classify truncated response bodies as transport errors and set a request timeout. Instrument public methods so recovered attempts do not appear as terminal failures.

## How it was found

Search-processing alert 701 and spans identified intermittent send errors and truncated response bodies.

## Prevention

Add retry and bulk upsert tests in `crates/opensearch_client/src/retry/test.rs` and `src/upsert/agent_session/test.rs`.

## Prior art

- [#9532](https://github.com/macro-inc/macro/pull/9532): Earlier change that preserved the cause of OpenSearch transport failures.
