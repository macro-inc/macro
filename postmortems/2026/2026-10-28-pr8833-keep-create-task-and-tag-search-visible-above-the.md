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
source: backfilled
---

# fix(tasks): keep Create Task and tag search visible above the phone keyboard

[#8833](https://github.com/macro-inc/macro/pull/8833), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

In the mobile task drawer, the Create Task button is cut off, and tags can't be picked by searching because the results are hidden.

Both come from the same cause. When the keyboard is up, the phone drawer is shorter than the composer, but the keyboard doesn't shrink the layout viewport.
- The composer is already at its minimum height, so the footer with Create Task falls below the visible part of the sheet.
- The tag picker opens below its trigger, which sits just above the keyboard. Kobalte's flip can't see the keyboard, so the search results end up behind it.

## Fix

- `TagPicker`: open above the trigger while the keyboard is visible (`top-start`), the same way the property pickers in `property/core/Root.tsx` already do. Desktop placement doesn't change.
- `ComposeTask`: in the touch popover sheet only, the footer sticks to the bottom of the sheet's scroll area so Create Task stays visible above the keyboard. It gets a solid background only while it is pinned over content, which an `IntersectionObserver` on the footer detects. At rest, a background would show as a band against the glass sheet. I rejected letting the description area shrink instead, because it is already at its minimum height.
- `docs/agent-guide/tasks.md`: describe the pinned footer and the tag picker placement.

Phone viewport (390×844) with a 390px keyboard simulated through the app's own keyboard state. Before is on the left, after on the right.

[Composer before](https://cursor.com/agents/bc-f3502a47-ba46-42a5-adb1-a26d60223d8b/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fbefore-composer-kb.png) [Composer after](https://cursor.com/agents/bc-f3502a47-ba46-42a5-adb1-a26d60223d8b/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fafter-composer-kb.png)

[Tag search before](https://cursor.com/agents/bc-f3502a47-ba46-42a5-adb1-a26d60223d8b/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fbefore-tags-kb.png) [Tag search after](https://cursor.com/agents/bc-f3502a47-ba46-42a5-adb1-a26d60223d8b/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fafter-tags-kb.png)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-f3502a47-ba46-42a5-adb1-a26d60223d8b?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-f3502a47-ba46-42a5-adb1-a26d60223d8b&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
