---
pr: 13302
title: "fix(home): keep the preview as it is when the keyboard lands on the item it shows"
date: 2026-12-03
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/home-view-context.test.tsx"
  - "apps/web/src/features/home/home-view-context.tsx"
  - "docs/agent-guide/home.md"
severity: user-facing
source: enriched
---

# fix(home): keep the preview as it is when the keyboard lands on the item it shows

[#13302](https://github.com/macro-inc/macro/pull/13302), merged 2026-12-03.

## Symptom

In a Home email preview, keyboard movement that landed on the already-selected item could make a subsequent thread shortcut drop focus to the page.

## Root cause

`home-view-context.tsx` relocated the preview even when the list reported its current item. That cleared the preview frame's inner-focus state.

## Fix

Keyboard following ignores a selection already shown in the preview. Explicit click and Enter still locate the selected item again.

## How it was found

The focus drop was reproduced on a preview build with the real preview frame.

## Prevention

`apps/web/src/features/home/home-view-context.test.tsx` adds cases for unchanged keyboard selection.

## Prior art

None found.
