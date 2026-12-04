---
pr: 8000
title: "fix(calls): add padding to New call dropdown menu"
date: 2026-10-13
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/NewMeetingButton.tsx"
severity: user-facing
source: backfilled
---

# fix(calls): add padding to New call dropdown menu

[#8000](https://github.com/macro-inc/macro/pull/8000), merged 2026-10-13.

## Symptom

The dropdown items were placed directly inside `Dropdown.Content` without being wrapped in a `Dropdown.Group`. This caused the menu items to appear without proper padding, making them flush against the container edges.

## Root cause

_not recorded_

## Fix

Fixes the "New call" dropdown menu on the Calls page to have proper padding, matching the standard menu styling used throughout the app.

## How it was found

_not recorded_

## Prevention

- Verified `just check` passes
- Unit tests pass (`bun run test src/features/channel/Call/tests/new-meeting-button.test.tsx`)
- Manually tested in browser - dropdown now displays with proper padding

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-333326a4-dd70-4aa7-bfb0-095f1e814d1c?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-333326a4-dd70-4aa7-bfb0-095f1e814d1c&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
