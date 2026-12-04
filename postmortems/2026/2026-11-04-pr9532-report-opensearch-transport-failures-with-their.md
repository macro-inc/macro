---
pr: 9532
title: "fix(search): report OpenSearch transport failures with their cause"
date: 2026-11-04
area: "search"
crates:
  - "opensearch_client"
paths:
  - "Cargo.lock"
  - "crates/opensearch_client/AGENTS.md"
  - "crates/opensearch_client/Cargo.toml"
  - "crates/opensearch_client/src/agent_session.rs"
  - "crates/opensearch_client/src/delete/agent_session.rs"
  - "crates/opensearch_client/src/delete/calendar_event.rs"
  - "crates/opensearch_client/src/delete/call_record.rs"
  - "crates/opensearch_client/src/delete/channel.rs"
  - "crates/opensearch_client/src/delete/chat.rs"
  - "crates/opensearch_client/src/delete/document.rs"
  - "crates/opensearch_client/src/delete/email.rs"
  - "crates/opensearch_client/src/delete/project.rs"
  - "crates/opensearch_client/src/error.rs"
  - "crates/opensearch_client/src/error/test.rs"
  - "crates/opensearch_client/src/search/channels.rs"
  - "crates/opensearch_client/src/search/model.rs"
  - "crates/opensearch_client/src/search/unified.rs"
  - "crates/opensearch_client/src/upsert.rs"
  - "crates/opensearch_client/src/upsert/agent_session.rs"
  - "crates/opensearch_client/src/upsert/agent_session/test.rs"
  - "crates/opensearch_client/src/upsert/calendar_event.rs"
  - "crates/opensearch_client/src/upsert/call_record.rs"
  - "crates/opensearch_client/src/upsert/channel_message.rs"
  - "crates/opensearch_client/src/upsert/chat_message.rs"
  - "crates/opensearch_client/src/upsert/document.rs"
  - "crates/opensearch_client/src/upsert/email.rs"
  - "crates/opensearch_client/src/upsert/project.rs"
severity: user-facing
source: enriched
---

# fix(search): report OpenSearch transport failures with their cause

[#9532](https://github.com/macro-inc/macro/pull/9532), merged 2026-11-04.

## Symptom

Agent session search reconcile failures were labeled as deserialization errors and omitted the underlying transport cause.

## Root cause

The OpenSearch client classified some send failures as decode errors and flattened the source chain with `Display`. Delete handling also tried decoding non-success response bodies before checking status.

## Fix

Classify send failures with typed operation and transport errors, preserving the source chain. Check delete response status before parsing the body.

## How it was found

_not recorded_

## Prevention

`crates/opensearch_client/src/error/test.rs` covers the transport error classification and details.

## Prior art

None found.
