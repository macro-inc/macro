---
pr: 3742
title: "Fix AI tools lexical client auth"
date: 2026-06-03
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/ai_tools/src/build_context.rs"
severity: user-facing
source: enriched
---

# Fix AI tools lexical client auth

[#3742](https://github.com/macro-inc/macro/pull/3742), merged 2026-06-03.

## Symptom

The Lexical service returned HTTP 401 when bot-triggered AI tools tried to initialize Markdown.

## Root cause

The shared `build_tool_service_context_from_env` constructed `LexicalClient` with the sync service authentication value.

## Fix

Construct `LexicalClient` with `document_storage_service_auth_key` in `ai_tools/src/build_context.rs`. Match the authentication value used by the separate cognition-service document tool context.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
