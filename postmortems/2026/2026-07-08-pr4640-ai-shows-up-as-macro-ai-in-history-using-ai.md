---
pr: 4640
title: "fix: ai shows up as \"Macro (AI)\" in history using AI namespace"
date: 2026-07-08
area: "repo"
crates: []
paths:
  - "js/app/bun.lock"
  - "js/app/packages/block-md/history/HistoryContext.tsx"
  - "js/app/packages/block-md/history/HistorySessionList.tsx"
  - "js/app/packages/block-md/history/utils.ts"
  - "js/app/packages/core/collab/ai-peer.ts"
  - "rust/cloud-storage/documents/src/outbound/editing_worker_client.rs"
severity: user-facing
source: enriched
---

# fix: ai shows up as "Macro (AI)" in history using AI namespace

[#4640](https://github.com/macro-inc/macro/pull/4640), merged 2026-07-08.

## Symptom

Document history could attribute AI edits to the account whose token the worker used.

## Root cause

The author lookup in `HistoryContext.tsx` resolved all peers through the peer-to-user map without recognizing AI editors separately.

## Fix

Resolve AI peers to the agent identity before consulting the peer map. Add the AI author label in the history utilities and use it as a fallback in `HistorySessionList.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
