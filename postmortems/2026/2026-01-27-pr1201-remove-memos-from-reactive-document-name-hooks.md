---
pr: 1201
title: "fix(block): remove memos from reactive document name hooks"
date: 2026-01-27
area: "block"
crates: []
paths:
  - "js/app/packages/core/util/currentBlockDocumentName.ts"
  - "js/app/packages/queries/history/history.ts"
severity: user-facing
source: enriched
---

# fix(block): remove memos from reactive document name hooks

[#1201](https://github.com/macro-inc/macro/pull/1201), merged 2026-01-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Return plain accessors from `useBlockDocumentName` and `useBlockDocumentDownloadName` in `currentBlockDocumentName.ts`. Do the same for `useUpdatedDssItemName` in `history.ts` and return `undefined` while history loads.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
