---
pr: 11121
title: "fix(menus): use custom status and priority icons"
date: 2026-11-17
area: "menus"
crates:
  - "web"
paths:
  - "apps/web/src/components/icon/system/README.md"
  - "apps/web/src/features/projects/components/project-row-menu.tsx"
  - "apps/web/src/features/soup/createSoupEntityActions.ts"
severity: user-facing
source: backfilled
---

# fix(menus): use custom status and priority icons

[#11121](https://github.com/macro-inc/macro/pull/11121), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Status and priority menu triggers use generic check and flag glyphs instead of the custom property icons.

## Fix

- Use the In Progress status glyph and High priority glyph for task and project menu triggers.
- Inherit monochrome menu text color without changing picker options or behavior.
- Document the canonical status and priority action icons.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
