---
pr: 11343
title: "fix(menus): list each title-menu tool once in the touch drawer"
date: 2026-11-18
area: "menus"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitFileMenu.test.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitFileMenu.tsx"
severity: user-facing
source: backfilled
---

# fix(menus): list each title-menu tool once in the touch drawer

[#11343](https://github.com/macro-inc/macro/pull/11343), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

On touch, a channel's title menu sheet listed Rename twice, or three times when the channel had a picture. The extra rows took the place of Set channel picture and Remove channel picture, and tapping any of them renamed the channel. Task: https://macro.com/app/task/01a1f024-9a92-726d-b42c-4a700d6620b8

The cause is in `SplitFileMenu`, not in the channel. Since #10561, each tool row's key came from `props.tools.indexOf(tool)`. Headers pass `tools` as a JSX array literal, and Solid rebuilds that array every time the prop is read. So `indexOf` found nothing, and every tool got the key `tool--1`. The touch drawer looks each row up by its key, so every tool in a section rendered as that section's first tool. The channel header has three tools in its `file` section: Rename and the two picture actions.

## Fix

- `SplitFileMenu.tsx`: give each tool its key from its position in `tools`, before tools whose condition is false are filtered out. Keys stay unique, and a tool keeps its key when an earlier tool is hidden.
- `SplitFileMenu.test.tsx`: three channel tools passed the way headers pass them. The test checks that the touch drawer and the desktop menu each list every tool once, and that tapping Set channel picture runs that action and not Rename.

This fix applies to every `SplitFileMenu`, not only the channel's. Among the other callers, only the channel header passes several freshly built tools in the same section on touch. Other callers pass tool objects that keep the same identity between reads, or have one tool per section. The desktop dropdown already rendered every tool correctly and is unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/components/SplitFileMenu.test.tsx`

## Prior art

_not recorded_
