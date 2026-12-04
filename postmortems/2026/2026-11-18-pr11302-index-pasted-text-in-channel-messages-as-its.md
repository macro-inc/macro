---
pr: 11302
title: "fix(search): index pasted text in channel messages as its content"
date: 2026-11-18
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/AGENTS.md"
  - "services/search_processing_service/src/outbound/agent_session_search.rs"
  - "services/search_processing_service/src/outbound/agent_session_search/test.rs"
  - "services/search_processing_service/src/parsers/message_text.rs"
  - "services/search_processing_service/src/parsers/message_text/test.rs"
  - "services/search_processing_service/src/parsers/mod.rs"
  - "services/search_processing_service/src/process/channel.rs"
  - "services/search_processing_service/src/process/channel/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): index pasted text in channel messages as its content

[#11302](https://github.com/macro-inc/macro/pull/11302), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Channel-message indexing flattens message text with `mention_utils`' strict parse, which drops every tag it does not know. That includes `<m-paste>`, which the composer writes for a plain-text paste over 1,500 characters, so pasted text in a channel message could not be found by its content.

## Fix

- `parsers/message_text.rs` holds `with_pastes_as_content(text, flatten)`: the paste handling agent-session search gained in #11278, moved here so both indexes share it. A paste is written as its `content`; the markup around it goes through the caller's flattener, the strict parse with its raw fallback for channels and the lenient parse for agent sessions.
- The channel parse-error log no longer includes the parse error, whose input is the rest of the message.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
