---
pr: 1617
title: "fix(entity): add attached items fallback for empty latest message"
date: 2026-02-20
area: "entity"
crates: []
paths:
  - "js/app/packages/entity/src/composed/ListEntity.tsx"
severity: user-facing
source: enriched
---

# fix(entity): add attached items fallback for empty latest message

[#1617](https://github.com/macro-inc/macro/pull/1617), merged 2026-02-20.

## Symptom

A list row with an attachment-only latest message had no useful message preview.

## Root cause

`NarrowLayout` and `WideLayout` in `js/app/packages/entity/src/composed/ListEntity.tsx` rendered latest-message text without an attachment fallback.

## Fix

Both layouts use an attached-items fallback when the latest message has no text. Rows with message text continue to show the text preview.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
