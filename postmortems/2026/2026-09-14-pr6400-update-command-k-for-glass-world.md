---
pr: 6400
title: "fix(ui): update command k for glass world"
date: 2026-09-14
area: "ui"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/CommandMenu.tsx"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: enriched
---

# fix(ui): update command k for glass world

[#6400](https://github.com/macro-inc/macro/pull/6400), merged 2026-09-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`CommandMenu.tsx` switches the category strip from inset tabs to the shared bubble-style tabs. It gives the category strip and footer transparent backgrounds and updates the navigation guide to match.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
