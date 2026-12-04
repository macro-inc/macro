---
pr: 3742
title: "Fix AI tools lexical client auth"
date: 2026-06-03
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/ai_tools/src/build_context.rs"
severity: user-facing
source: backfilled
---

# Fix AI tools lexical client auth

[#3742](https://github.com/macro-inc/macro/pull/3742), merged 2026-06-03.

## Symptom

_not recorded_

## Root cause

DCS builds its document tool context separately and already passes the internal auth value to LexicalClient. Macro bot triggers run through DSS's shared ai_tools::build_tool_service_context_from_env path, which was incorrectly passing SYNC_SERVICE_AUTH_KEY to LexicalClient. That made lexical-service return 401s while initializing markdown from bot-triggered tool calls even though the same operation worked from DCS.

## Fix

Fix the AI tools lexical client to authenticate with the DSS internal auth value instead of the sync-service key.

## How it was found

_not recorded_

## Prevention

- SQLX_OFFLINE=true cargo check -p ai_tools
- git diff --check

## Prior art

_not recorded_
