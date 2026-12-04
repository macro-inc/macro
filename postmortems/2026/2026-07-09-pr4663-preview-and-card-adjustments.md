---
pr: 4663
title: "fix(inbox): preview and card adjustments"
date: 2026-07-09
area: "inbox"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-filters-bar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/use-preview-pane-visibility.ts"
  - "js/app/packages/app/component/next-soup/soup-view/views/inbox/InboxCard.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/inbox/InboxListEntity.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/inbox/inbox-card-layouts.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/inbox/utils.ts"
severity: user-facing
source: enriched
---

# fix(inbox): preview and card adjustments

[#4663](https://github.com/macro-inc/macro/pull/4663), merged 2026-07-09.

## Symptom

The Soup preview button remained available in panes too narrow for a preview.

## Root cause

The filter toolbar did not use the preview pane's width check when presenting the control.

## Fix

`SoupFiltersBar` disables the preview button and changes its tooltip when `isWideSplitPanel` is false. The patch also adjusts inbox card and row layouts.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
