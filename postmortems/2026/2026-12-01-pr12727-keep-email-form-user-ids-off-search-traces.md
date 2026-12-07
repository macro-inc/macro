---
pr: 12727
title: "fix(search): keep email-form user ids off search traces"
date: 2026-12-01
area: "search"
crates:
  - "channels"
  - "name_search"
  - "search_service"
paths:
  - "crates/channels/src/outbound/channel_name.rs"
  - "crates/channels/src/outbound/channel_name/test.rs"
  - "crates/name_search/src/channel.rs"
  - "crates/name_search/src/channel/test.rs"
  - "crates/search_service/src/api/search/agent_session.rs"
  - "crates/search_service/src/api/search/calendar_event.rs"
  - "crates/search_service/src/api/search/call_record.rs"
  - "crates/search_service/src/api/search/channel.rs"
  - "crates/search_service/src/api/search/chat.rs"
  - "crates/search_service/src/api/search/crm_company.rs"
  - "crates/search_service/src/api/search/document.rs"
  - "crates/search_service/src/api/search/email.rs"
  - "crates/search_service/src/api/search/enrich.rs"
  - "crates/search_service/src/api/search/project.rs"
  - "crates/search_service/src/api/search/simple.rs"
  - "crates/search_service/src/api/search/simple/simple_call_record.rs"
  - "crates/search_service/src/api/search/simple/simple_channel.rs"
  - "crates/search_service/src/api/search/simple/simple_chat.rs"
  - "crates/search_service/src/api/search/simple/simple_document.rs"
  - "crates/search_service/src/api/search/simple/simple_project.rs"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "crates/search_service/src/api/search/unified.rs"
severity: user-facing
source: enriched
---

# fix(search): keep email-form user ids off search traces

[#12727](https://github.com/macro-inc/macro/pull/12727), merged 2026-12-01.

## Symptom

Search spans and log messages could record user identifiers that contain email addresses.

## Root cause

Tracing captured unskipped user arguments and some search log and error paths included the raw ID explicitly.

## Fix

Skip raw identifiers in search instrumentation and remove them from request logs and invalid-ID errors. Record the opaque authentication ID on the unified search root span when available.

## How it was found

_not recorded_

## Prevention

Add span-field coverage in `crates/search_service/src/api/search/simple/simple_unified/test.rs`, `crates/name_search/src/channel/test.rs` and `crates/channels/src/outbound/channel_name/test.rs`.

## Prior art

- [#10560](https://github.com/macro-inc/macro/pull/10560): Earlier change to remove user-supplied search text from search traces.
