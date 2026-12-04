---
pr: 4771
title: "fix(channels): extract bot message mentions via lexical service"
date: 2026-07-13
area: "channels"
crates:
  - "ai_tools"
  - "channels"
  - "document_cognition_service"
  - "document_storage_service"
  - "lexical-core"
  - "lexical-service"
  - "lexical_client"
  - "lexical_mention_extractor"
  - "mcp_service"
  - "memory"
paths:
  - ".github/workspace-dep-closures.json"
  - "Cargo.lock"
  - "crates/ai_tools/Cargo.toml"
  - "crates/ai_tools/src/build_context.rs"
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/channels/src/domain/ports.rs"
  - "crates/channels/src/domain/service.rs"
  - "crates/channels/src/domain/service/test.rs"
  - "crates/lexical_client/src/parse_markdown.rs"
  - "crates/lexical_mention_extractor/Cargo.toml"
  - "crates/lexical_mention_extractor/src/lib.rs"
  - "crates/memory/src/context.rs"
  - "packages/lexical-core/tests/channel-mentions.test.ts"
  - "packages/lexical-core/utils/markdown-mentions.ts"
  - "packages/lexical-core/utils/mentions.ts"
  - "services/document_cognition_service/src/api/context/test.rs"
  - "services/document_cognition_service/src/main.rs"
  - "services/document_storage_service/Cargo.toml"
  - "services/document_storage_service/src/api/context.rs"
  - "services/document_storage_service/src/main.rs"
  - "services/lexical-service/src/endpoints/mentions.ts"
  - "services/lexical-service/src/index.ts"
  - "services/mcp_service/src/context.rs"
severity: user-facing
source: enriched
---

# fix(channels): extract bot message mentions via lexical service

[#4771](https://github.com/macro-inc/macro/pull/4771), merged 2026-07-13.

## Symptom

References in bot-authored channel messages were not tracked as mentions.

## Root cause

The bot channel service had no extractor to derive structured mentions from message
content.

## Fix

`crates/channels/src/domain/ports.rs` defines a mention extraction port. Bot channel
tool wiring in `crates/ai_tools/src/tool_context.rs` uses `LexicalMentionExtractor`,
which calls the new lexical-service mentions endpoint.

## How it was found

_not recorded_

## Prevention

`packages/lexical-core/tests/channel-mentions.test.ts` adds coverage for extracting
channel mentions, and `crates/channels/src/domain/service/test.rs` adds service tests
for the extraction path.

## Prior art

- [#4410](https://github.com/macro-inc/macro/pull/4410): Also addresses handling of bot mentions in channel content.
