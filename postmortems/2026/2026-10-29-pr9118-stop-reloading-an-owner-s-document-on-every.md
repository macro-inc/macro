---
pr: 9118
title: "fix(documents): stop reloading an owner's document on every access poll"
date: 2026-10-29
area: "documents"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/access-requests/core/types.ts"
  - "apps/web/src/features/drive-view/components/FileDetail.test.tsx"
  - "apps/web/src/features/drive-view/components/FileDetail.tsx"
  - "apps/web/src/lib/core/internal/BlockLoader.test.tsx"
  - "apps/web/src/lib/core/internal/BlockLoader.tsx"
severity: user-facing
source: enriched
---

# fix(documents): stop reloading an owner's document on every access poll

[#9118](https://github.com/macro-inc/macro/pull/9118), merged 2026-10-29.

## Symptom

An owner could see a document reload every 30 seconds, restarting the document queries and collaboration session.

## Root cause

`FileDetailLoadGate` and `BlockLoader` compared the loaded `owner` level with the polling confirmation of `edit` as a permission change.

## Fix

`matchesConfirmedAccess` treats owner as matching confirmed edit. `FileDetail.tsx` and `BlockLoader.tsx` use it before deciding to reload.

## How it was found

_not recorded_

## Prevention

`FileDetail.test.tsx` and `BlockLoader.test.tsx` cover polling an owned document.

## Prior art

None found.
