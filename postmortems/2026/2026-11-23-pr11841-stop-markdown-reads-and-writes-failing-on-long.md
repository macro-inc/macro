---
pr: 11841
title: "fix(ai-editing-worker): stop markdown reads and writes failing on long notes"
date: 2026-11-23
area: "ai-editing-worker"
crates:
  - "ai-editing-worker"
paths:
  - "bun.lock"
  - "services/ai-editing-worker/AGENTS.md"
  - "services/ai-editing-worker/package.json"
  - "services/ai-editing-worker/src/endpoints/markdown.ts"
  - "services/ai-editing-worker/src/markdown/body.test.ts"
  - "services/ai-editing-worker/src/markdown/body.ts"
  - "services/ai-editing-worker/src/spreadsheet/runtime.test.ts"
  - "services/ai-editing-worker/src/sync-document.ts"
severity: user-facing
source: backfilled
---

# fix(ai-editing-worker): stop markdown reads and writes failing on long notes

[#11841](https://github.com/macro-inc/macro/pull/11841), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

SDK markdown reads and writes (`contentWithRevision` / `setContent`) fail for good on long-lived or long notes. The storage service answers 502 `read_failed` / `write_failed` because the editing worker's `POST /markdown` gets a 413 from sync-service in two ways:

1. **Long history.** The worker loads the full `/state` snapshot, history included. Once that passes sync-service's 4 MiB limit, every read and write of the document fails, even when its current content is small.
2. **Structural edits on long notes.** The block diff's LCS table is capped at 4M cells. When the changed span is longer than about 2000 blocks on each side (for example, two edits near opposite ends of a 3000-paragraph note), the whole span is removed and reinserted. That comes to about 300k operations, over sync-service's 100k-operation update limit.

Over the last week, traces show about 100k failed markdown writes and 47k failed reads with this 413, spread across about 55 documents.

## Fix

```
before: worker ── GET /state ───────────────► full snapshot + history  (> 4 MiB → 413)
after:  worker ── GET /state?shallow=true ──► current content, same revision

block diff: trim shared prefix/suffix ─► middle ≤ 4M cells: LCS (unchanged)
                                       └► larger middle: Myers, ≤ 2000 changed blocks
                                                        └► more: replace the middle (as before)
```

Shallow state carries the same editable revision. sync-service's own tests already show that updates built from it apply, and the Rust sync client already reads it this way.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `services/ai-editing-worker/src/markdown/body.test.ts`
- `services/ai-editing-worker/src/spreadsheet/runtime.test.ts`

## Prior art

_not recorded_
