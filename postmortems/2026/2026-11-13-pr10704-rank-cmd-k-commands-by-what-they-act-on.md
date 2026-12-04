---
pr: 10704
title: "fix(search): rank Cmd+K commands by what they act on"
date: 2026-11-13
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/rank-command-search-items.test.ts"
  - "apps/web/src/features/command/rank-command-search-items.ts"
severity: user-facing
source: backfilled
---

# fix(search): rank Cmd+K commands by what they act on

[#10704](https://github.com/macro-inc/macro/pull/10704), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A Cmd+K command's label starts with its verb ("Go to Settings", "Change theme"), so a query for the thing it opens only matched inside the label and ranked below every title starting with the query: on dev, "settings" listed eight tasks above Go to Settings, and "email" or "calendar" pushed Go to Email and Go to Calendar off the first screen. A command whose label ends in the query from a later word now ranks under exact names and above names that only start with the query, and a later word starting with the query ranks with names starting with it, while scores still use the whole label, so an entity titled exactly "Settings" stays first and commands in one tier keep their order. The tier is set inside the existing ranking call, so typing adds no ranking pass; verb-last labels (German "Einstellungen ein-/ausblenden") are unchanged, and the touch search screen lists no commands.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/rank-command-search-items.test.ts`

## Prior art

_not recorded_
