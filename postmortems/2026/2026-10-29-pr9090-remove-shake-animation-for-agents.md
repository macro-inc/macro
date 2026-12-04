---
pr: 9090
title: "fix(sidebar): remove shake animation for agents"
date: 2026-10-29
area: "sidebar"
crates:
  - "web"
paths:
  - "apps/web/src/components/icon/system/README.md"
  - "apps/web/src/components/icon/system/icon-motion.test.ts"
  - "apps/web/src/components/icon/system/icon-motion.ts"
severity: user-facing
source: backfilled
---

# fix(sidebar): remove shake animation for agents

[#9090](https://github.com/macro-inc/macro/pull/9090), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

The Agents sparkle in the left sidebar still moved on press after
rotation was removed. That leftover press-and-settle read as a shake.

MACRO-4293

## Fix

- Treat `sparkle` (including fill and bold) as a still glyph in
  `icon-motion.ts`, so the outer sidebar Agents icon and other sparkle
  controls no longer scale or rotate.
- Update the icon-motion tests and the icon system README to match.
- Leave other rail icon motion, working indicators, and unread dots
  unchanged.



<div><a href="https://cursor.com/agents/bc-7d741d77-e2ba-4537-b1fa-f0b61ab1f3cd?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-7d741d77-e2ba-4537-b1fa-f0b61ab1f3cd&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/icon/system/icon-motion.test.ts`

## Prior art

_not recorded_
