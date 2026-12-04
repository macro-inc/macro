---
pr: 7199
title: "fix(md): navigate to comment notifications on the first click"
date: 2026-09-29
area: "md"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/comments/MessageCommentsProvider.test.tsx"
  - "apps/web/src/features/block-md/comments/MessageCommentsProvider.tsx"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: backfilled
---

# fix(md): navigate to comment notifications on the first click

[#7199](https://github.com/macro-inc/macro/pull/7199), merged 2026-09-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Opening an inline-comment notification while its document loads could consume the navigation before the editor finished initializing, leaving the user at the top until a second click. Wait for the editor's location-ready signal and for the target mark to attach before scrolling, highlighting the reply, and marking the navigation handled.

Adds regression coverage for both data/editor load orders, detached editors, and repeat navigation without stealing focus on background refresh. Updates the document browser-verification guide.

Validation:
- All 75 markdown tests pass after merging current main, including four navigation regressions.
- TypeScript and `just check` pass.
- Browser-verified initial loading and repeat navigation on an existing dev document with an inline root and reply. The reported production document was unavailable in the authenticated dev workspace.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/comments/MessageCommentsProvider.test.tsx`

## Prior art

_not recorded_
