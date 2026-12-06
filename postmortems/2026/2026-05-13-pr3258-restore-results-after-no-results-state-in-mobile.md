---
pr: 3258
title: "fix(mentions): restore results after no-results state in mobile mentions menu"
date: 2026-05-13
area: "mentions"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
severity: user-facing
source: enriched
---

# fix(mentions): restore results after no-results state in mobile mentions menu

[#3258](https://github.com/macro-inc/macro/pull/3258), merged 2026-05-13.

## Symptom

The mobile mentions menu could stay blank after a no-results search even when the next query had matches.

## Root cause

An empty result set unmounted `VirtualizedItemList`. On remount, an async item update could happen before layout settled, leaving the virtualizer observing an element with zero height.

## Fix

In `MentionsMenu.tsx`, keep the virtualized list mounted in view-all mode and show the empty message next to it. Keep the empty-results conditional inside the separate buckets branch.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2718](https://github.com/macro-inc/macro/pull/2718): Earlier change to the mobile mentions result flow.
