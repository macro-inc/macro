---
pr: 987
title: "fix(ai): list tool text"
date: 2026-01-15
area: "ai"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/tool/ListDocuments.tsx"
severity: user-facing
source: enriched
---

# fix(ai): list tool text

[#987](https://github.com/macro-inc/macro/pull/987), merged 2026-01-15.

## Symptom

The AI list-documents tool labeled its count as `Search Results`.

## Root cause

_not recorded_

## Fix

Update `ListDocumentsToolResponse` in `ListDocuments.tsx` to display `Found … Documents`. Use an accented span for the count.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
