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
source: enriched
---

# fix(settings): link team GitHub prompt to integrations page

[#7633](https://github.com/macro-inc/macro/pull/7633), merged 2026-10-06.

## Symptom

The prompt to connect a GitHub account in Team settings gave no way to open the connection screen.

## Root cause

`Team.tsx` rendered the connection prerequisite as muted text.

## Fix

The row uses the shared `ConnectAction` to open Integrations through the settings navigation API. It keeps a loading label while the link status is pending.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
