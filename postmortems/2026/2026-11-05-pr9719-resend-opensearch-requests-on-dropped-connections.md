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
source: backfilled
---

# fix(search-processing): resend OpenSearch requests on dropped connections (alert 701)

[#9719](https://github.com/macro-inc/macro/pull/9719), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Alert 701 fires because Internal span errors on search-processing-service are abnormally high. The errors are intermittent OpenSearch transport failures on `reconcile_agent_session_parent`, `reconcile_agent_session_bulk`, and `bulk_upsert_email_messages`: "error sending request", and "error decoding response body" when a response is cut off. The domain itself is healthy. Each failure happens on attempt 1, and the event-level retry about 1 s later succeeds on a new connection. Failures arrive in bursts, with several unrelated agent-session and email writes failing in the same millisecond.

Root cause:

- Workspace feature unification turns on reqwest's HTTP/2 for every crate. The `opensearch` client therefore negotiates HTTP/2, and all of a process's OpenSearch requests multiplex over one connection.
- When the domain's front end recycles that connection, every in-flight request fails together.
- The client had no resend and no request timeout.
- The agent-session handler logged every failed attempt at ERROR, and inner `instrument(err)` spans recorded each failed attempt. As a result, even an event whose retry succeeded produced Internal error spans.

## Fix

```
OpensearchClient::bulk_upsert_email_messages  (instrument err: final outcome only)
  └─ resend_on_lost_connection
       ├─ attempt 1 ── connection closed / GOAWAY / body cut ─┐
       ├─ 100 ms → attempt 2 (new connection) ── ok ──────────┴─> Ok
       └─ 400 ms → attempt 3 ── still lost → RequestFailed{ConnectionClosed}
  timeout or HTTP error status → returned immediately, never resent
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
