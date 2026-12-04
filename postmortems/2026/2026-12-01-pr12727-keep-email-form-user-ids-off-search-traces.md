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
source: backfilled
---

# fix(search): keep email-form user ids off search traces

[#12727](https://github.com/macro-inc/macro/pull/12727), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

A Macro user id is an email address (`macro|<address>`), and search traces recorded it on most of their spans: `#[tracing::instrument]` records every argument it doesn't skip, and these took `user_id: &str` without skipping it. Two log events in the search handlers named it too, and an id that failed to parse was written into the error, which each span's error event records. The observability rule says to skip user ids or use `skip_all` with explicit fields.

## Fix

- `search_service`: the unified search's root span (`perform_unified_search`) records the caller as `fusionauth_user_id` instead of `user_id`, as other services' spans do, and leaves it off when the caller has none (internal callers usually send no FusionAuth id). The `unified_search` and `simple_unified_search` log events drop `user_id`. `SearchError::InvalidUserId` no longer carries the id it refused, so neither the error event nor the 401 body repeats it. The fifteen spans that enrich and filter its hits (`enrich_*`, `enrich_search_response`, `filter_*`) skip `user_id`. They sit in the root span's trace, so the caller stays findable by that id.
- `name_search::search_channel_names`: no longer records the user id.
- `channels::outbound::channel_name::batch_resolve_channel_names`: `skip_all` with `channel_count`. It recorded the viewer's user id and every channel id it resolved.
- Tests: the root span's field list now names `fusionauth_user_id`, a caller without one leaves the field off, and one test polls each of the fifteen enrich and filter functions once over an unreachable handler state and checks no span holds a user id. The channel name search and the batch lookup get a span test each. Each of these fails without the change.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
