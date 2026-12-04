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
source: backfilled
---

# fix(search): report OpenSearch transport failures with their cause

[#9532](https://github.com/macro-inc/macro/pull/9532), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Agent-session reconciles in search-processing began failing about 65% of the time, reported as `DeserializationFailed`: "error deserializing response body ... error sending request for url (...)". That label is wrong. The OpenSearch client mapped `.send()` failures (connect, TLS, timeout, or a connection closed or reset) to `DeserializationFailed` in the agent-session path and to `Unknown` elsewhere. It also built the details with `to_string()`, and reqwest 0.13's `Display` omits the cause. So every transport failure in the crate read as just "error sending request for url (...)", and neither the label nor the text said what failed.

A load-balancer error page on the agent-session prune or delete step was also mislabeled. `check_delete_response` parsed the body as JSON before checking the status, so a 502 HTML page surfaced as `DeserializationFailed`, and the page itself was lost.

## Fix

```
before: send() Err -> DeserializationFailed { details: "error sending request for url (...)" }
after:  send() Err -> RequestFailed { details: "error sending request for url (...): client error (SendRequest): connection closed before message completed" }
```

`error_chain` walks the error's source chain and skips the repeated reqwest message that `opensearch::Error` displays.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
