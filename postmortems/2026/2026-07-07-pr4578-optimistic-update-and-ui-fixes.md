---
pr: 4578
title: "fix(inbox): optimistic update and ui fixes"
date: 2026-07-07
area: "inbox"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/inbox/inbox-card-layouts.tsx"
  - "js/app/packages/core/types/index.ts"
  - "js/app/packages/queries/soup/normalized-cache/normalizer.ts"
  - "js/app/packages/queries/soup/normalized-cache/operations.ts"
severity: user-facing
source: enriched
---

# fix(inbox): optimistic update and ui fixes

[#4578](https://github.com/macro-inc/macro/pull/4578), merged 2026-07-07.

## Symptom

Inbox channel threads could miss updates, and direct-message rows could show the wrong sender name.

## Root cause

The notification invalidator in `soup-view.tsx` lacked a thread-specific branch. The optimistic timestamp code also grouped channel threads with calls despite their differing timestamp fields.

## Fix

Refetch and invalidate channel threads named by mention and reply notifications, and use the thread timestamp field in `normalized-cache/operations.ts`. Update inbox row sender display, seen filters, and the preview empty state.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
