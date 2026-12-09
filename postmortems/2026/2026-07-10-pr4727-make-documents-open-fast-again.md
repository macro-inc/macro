---
pr: 4727
title: "fix: make documents open fast again"
date: 2026-07-10
area: "repo"
crates: []
paths:
  - "js/app/packages/block-md/history/HistoryContext.tsx"
severity: user-facing
source: enriched
---

# fix: make documents open fast again

[#4727](https://github.com/macro-inc/macro/pull/4727), merged 2026-07-10.

## Symptom

Markdown documents opened slowly while their history panel was closed.

## Root cause

`HistoryProvider` supplied the document ID to history and peer queries even while the panel was closed.

## Fix

In `block-md/history/HistoryContext.tsx`, pass the document ID only while history is open. Supply disabled-query sentinel values when closed so the requests wait for the panel.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
