---
pr: 7437
title: "fix: enable calendar scheduling by default in dev"
date: 2026-10-03
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "docs/CALENDAR_SCHEDULING_V1.md"
severity: user-facing
source: enriched
---

# fix: enable calendar scheduling by default in dev

[#7437](https://github.com/macro-inc/macro/pull/7437), merged 2026-10-03.

## Symptom

Calendar scheduling was hidden in development unless the flag was explicitly enabled.

## Root cause

The scheduling flag did not use the shared development default.

## Fix

`featureFlags.ts` uses `onInDev` for calendar scheduling. The existing explicit override and production flag still determine availability in their respective cases.

## How it was found

_not recorded_

## Prevention

`docs/AGENT_GUIDE/surfaces.md` and `docs/CALENDAR_SCHEDULING_V1.md` update the expected dev and production defaults.

## Prior art

- [#6608](https://github.com/macro-inc/macro/pull/6608): The scheduling change this development-default fix follows.
