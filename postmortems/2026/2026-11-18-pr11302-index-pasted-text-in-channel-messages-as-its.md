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
source: enriched
---

# fix(search): index pasted text in channel messages as its content

[#11302](https://github.com/macro-inc/macro/pull/11302), merged 2026-11-18.

## Symptom

Search could not find the contents of a long paste in a channel message.

## Root cause

The strict mention parser dropped the unrecognized `m-paste` element during indexing.

## Fix

Extract `with_pastes_as_content` into `parsers/message_text.rs` and use it for channel messages and agent sessions. Preserve the text inside a paste alongside the caller's existing text conversion.

## How it was found

_not recorded_

## Prevention

The search processing tests cover flattened text with pasted content.

## Prior art

- [#11278](https://github.com/macro-inc/macro/pull/11278): implemented paste content handling for agent-session search.
