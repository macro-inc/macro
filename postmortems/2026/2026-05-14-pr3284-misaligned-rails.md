---
pr: 3284
title: "fix(channel): misaligned rails"
date: 2026-05-14
area: "channel"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/views/tasks/TaskListHeader.tsx"
  - "js/app/packages/app/component/side-panel/SidePanel.tsx"
  - "js/app/packages/app/index.css"
  - "js/app/packages/block-md/component/DispatchAgentMenu.tsx"
severity: user-facing
source: enriched
---

# fix(channel): misaligned rails

[#3284](https://github.com/macro-inc/macro/pull/3284), merged 2026-05-14.

## Symptom

The layout rails were misaligned.

## Root cause

_not recorded_

## Fix

`SidePanel.tsx` reduces the maximum side-panel width from 440 to 380 pixels, and `TaskListHeader.tsx` removes the bottom border. `app/index.css` removes the desktop message margin, and `DispatchAgentMenu.tsx` drops the branch-copy hotkey label.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
