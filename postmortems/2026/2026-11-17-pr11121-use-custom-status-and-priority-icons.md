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
source: enriched
---

# fix(menus): use custom status and priority icons

[#11121](https://github.com/macro-inc/macro/pull/11121), merged 2026-11-17.

## Symptom

Task and project menus showed generic check and flag icons beside status and priority actions.

## Root cause

Their action triggers used generic glyphs in place of the property glyphs.

## Fix

Use the In Progress and High property glyphs for the respective triggers. The icons inherit the menu text color.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
