---
pr: 8833
title: "fix(tasks): keep Create Task and tag search visible above the phone keyboard"
date: 2026-10-28
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/ComposeTask.tsx"
  - "apps/web/src/features/property/tags/TagPicker.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(tasks): keep Create Task and tag search visible above the phone keyboard

[#8833](https://github.com/macro-inc/macro/pull/8833), merged 2026-10-28.

## Symptom

The mobile task drawer hid Create Task and tag search results when the keyboard opened.

## Root cause

The keyboard reduced visible drawer space without reducing the layout viewport. The footer fell below the visible area and the tag picker still opened downward.

## Fix

Pin the `ComposeTask` footer within the touch drawer's scroll area. In `TagPicker.tsx`, place the picker above its trigger when the keyboard is visible.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#8708](https://github.com/macro-inc/macro/pull/8708): It addressed fitting the task composer footer on phones.
