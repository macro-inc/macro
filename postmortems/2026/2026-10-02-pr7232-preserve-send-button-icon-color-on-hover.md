---
pr: 7232
title: "fix(ui): preserve send button icon color on hover"
date: 2026-10-02
area: "ui"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/SendButton.tsx"
severity: user-facing
source: backfilled
---

# fix(ui): preserve send button icon color on hover

[#7232](https://github.com/macro-inc/macro/pull/7232), merged 2026-10-02.

## Symptom

The send button uses a dark background (`bg-ink` / `bg-composer-action`) with a light icon (`text-surface-4` / `text-composer-action-ink`). When hovering, the Button component's base hover style (`hover:text-ink`) was overriding the explicit text colors, making the icon turn to the same color as the button background.

## Root cause

_not recorded_

## Fix

Fix the send button hover state that was causing the arrow icon to turn white/invisible on hover.

## How it was found

_not recorded_

## Prevention

- Lint checks pass (`just check`)
- Verified the CSS class logic is correct


<div><a href="https://cursor.com/agents/bc-d7e1243a-8a65-4ba1-92da-36d69c47ee38?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-d7e1243a-8a65-4ba1-92da-36d69c47ee38&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
