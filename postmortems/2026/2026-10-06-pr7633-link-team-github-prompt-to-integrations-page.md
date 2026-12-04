---
pr: 7633
title: "fix(settings): link team GitHub prompt to integrations page"
date: 2026-10-06
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/Team.tsx"
severity: user-facing
source: backfilled
---

# fix(settings): link team GitHub prompt to integrations page

[#7633](https://github.com/macro-inc/macro/pull/7633), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In **Settings → Team → Connections**, the GitHub App row showed "Connect your GitHub account first" as plain muted text. You couldn't click it, and nothing pointed you to where to connect your account.

It now uses the shared `ConnectAction` from `integration-ui`, the same text-plus-up-right-arrow control as **Connect** in the Integrations view. Clicking it calls `openSettings('Connected')`, which opens the Integrations page (`/app/settings/connections`) in the same tab. On mobile it switches the settings sheet to Integrations. "Loading…" still shows while the GitHub link status loads.

## How it was found

_not recorded_

## Prevention

- `just check`: Biome and the code rules pass. The one ast-grep warning in `Team.tsx` was already there.
- `tsc --noEmit` for `apps/web` passes. The default `bun run check` runs out of memory on this VM, so I ran `tsc` with a larger heap.
- Browser test on the local Cursor Cloud stack: I signed in as a new user, created a team, and opened Settings → Team. The GitHub App row shows the arrow control. Clicking it navigates in the same tab to `/app/settings/connections`, and the Integrations page shows the GitHub **Account → Connect ↗** row.

[Team settings GitHub App row with arrow](https://cursor.com/agents/bc-addc920b-4ff6-44d0-b7c8-36951d34e67c/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fteam-settings-github-row-before.png)
[Integrations page after clicking](https://cursor.com/agents/bc-addc920b-4ff6-44d0-b7c8-36951d34e67c/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fintegrations-after-click.png)
[team-settings-github-link-to-integrations.mp4](https://cursor.com/agents/bc-addc920b-4ff6-44d0-b7c8-36951d34e67c/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fteam-settings-github-link-to-integrations.mp4)

Note: like the other settings links that call `openSettings` (for example "Email settings" on the Integrations page), this link replaces the current history entry. Browser Back therefore skips the Team page and goes to the settings page before it.

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-addc920b-4ff6-44d0-b7c8-36951d34e67c?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-addc920b-4ff6-44d0-b7c8-36951d34e67c&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
