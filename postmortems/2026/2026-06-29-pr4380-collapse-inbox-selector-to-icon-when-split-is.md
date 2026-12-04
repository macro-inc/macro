---
pr: 4380
title: "fix(multi-inbox): collapse inbox selector to icon when split is narrow"
date: 2026-06-29
area: "multi-inbox"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/inbox-selector.tsx"
severity: user-facing
source: enriched
---

# fix(multi-inbox): collapse inbox selector to icon when split is narrow

[#4380](https://github.com/macro-inc/macro/pull/4380), merged 2026-06-29.

## Symptom

The compose button could overlap the inbox selector in a narrow split.

## Root cause

`InboxSelector` retained its labeled trigger width as neighboring header items collapsed.

## Fix

Register the selector as a `CollapsibleHeaderItem` in `inbox-selector.tsx`. Use an icon-only trigger when space is limited while keeping the dropdown and accessible label.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
