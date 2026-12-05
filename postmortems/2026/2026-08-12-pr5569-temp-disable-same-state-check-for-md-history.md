---
pr: 5569
title: "fix(md): temp disable same state check for md history"
date: 2026-08-12
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/history/HistoryContext.tsx"
severity: user-facing
source: enriched
---

# fix(md): temp disable same state check for md history

[#5569](https://github.com/macro-inc/macro/pull/5569), merged 2026-08-12.

## Symptom

_not recorded_

## Root cause

`HistoryProvider` checked out the editor state at both ends of each history session and serialized both states to decide which sessions to hide.

## Fix

Temporarily remove same-state filtering in `block-md/history/HistoryContext.tsx`. Return the sessions directly from `sessionize(events)`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
