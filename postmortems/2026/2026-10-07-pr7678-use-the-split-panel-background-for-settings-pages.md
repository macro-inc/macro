---
pr: 7678
title: "fix(settings): use the split panel background for settings pages"
date: 2026-10-07
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Bots/BotCreatePage.tsx"
  - "apps/web/src/features/channel/Bots/BotDetailPage.tsx"
  - "apps/web/src/features/settings/components/settings-sidebar.tsx"
  - "apps/web/src/features/settings/primitives.tsx"
severity: user-facing
source: enriched
---

# fix(settings): use the split panel background for settings pages

[#7678](https://github.com/macro-inc/macro/pull/7678), merged 2026-10-07.

## Symptom

Settings pages appeared slightly tinted beside other splits.

## Root cause

The settings shell, sidebar, and bot pages mixed the panel color with ink.

## Fix

The settings and bot pages use `bg-panel`, and the sidebar drops its background override. Settings follows the standard split focus dimming.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
