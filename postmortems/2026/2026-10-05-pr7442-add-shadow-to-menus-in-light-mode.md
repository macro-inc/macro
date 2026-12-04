---
pr: 7442
title: "fix: add shadow to menus in light mode"
date: 2026-10-05
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/index.css"
severity: user-facing
source: backfilled
---

# fix: add shadow to menus in light mode

[#7442](https://github.com/macro-inc/macro/pull/7442), merged 2026-10-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Menus and dropdowns using the `menu-surface` utility (dropdowns, popovers, selects) had no visual separation from the background in light mode since the utility explicitly set `shadow-none`. Dark mode relies on glass effects for separation, but light mode needs a drop shadow.

## How it was found

_not recorded_

## Prevention

Verified in browser with light mode enabled:
- Status dropdown menus show proper shadow
- User profile menu shows proper shadow
- All menus using `menu-surface` utility now have visual separation from the background

[Status dropdown with shadow in light mode](https://cursor.com/agents/bc-9ccc904b-a754-44c8-ba8d-3c1d4a7af559/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Flight-mode-dropdown-menu-shadow.webp)

[User menu with shadow in light mode](https://cursor.com/agents/bc-9ccc904b-a754-44c8-ba8d-3c1d4a7af559/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Flight-mode-user-menu-final.webp)

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-9ccc904b-a754-44c8-ba8d-3c1d4a7af559?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-9ccc904b-a754-44c8-ba8d-3c1d4a7af559&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
