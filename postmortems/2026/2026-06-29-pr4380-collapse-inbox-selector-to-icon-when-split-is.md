---
pr: 4380
title: "fix(multi-inbox): collapse inbox selector to icon when split is narrow"
date: 2026-06-29
area: "multi-inbox"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/inbox-selector.tsx"
severity: user-facing
source: backfilled
---

# fix(multi-inbox): collapse inbox selector to icon when split is narrow

[#4380](https://github.com/macro-inc/macro/pull/4380), merged 2026-06-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In a narrow split the inbox selector pill kept its width while the compose button shrank, so the orange button overlapped the "All inboxes" pill. Register the inbox selector as a `CollapsibleHeaderItem` (like the tabs/search/compose neighbors) so it collapses to an icon-only trigger when the header runs out of room, keeping its `aria-label` and dropdown intact.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
