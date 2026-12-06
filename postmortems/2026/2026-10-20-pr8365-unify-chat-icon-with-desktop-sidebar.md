---
pr: 8365
title: "fix(mobile): unify Chat icon with desktop sidebar"
date: 2026-10-20
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/mobile-dock-views.ts"
severity: user-facing
source: enriched
---

# fix(mobile): unify Chat icon with desktop sidebar

[#8365](https://github.com/macro-inc/macro/pull/8365), merged 2026-10-20.

## Symptom

The mobile dock showed a Channels label and hash icon where the desktop sidebar showed Chat.

## Root cause

The mobile Chat route used the channel icon configuration in `mobile-dock-views.ts`.

## Fix

Label the entry Chat and use `ChatsCircleIcon` and `ChatsCircleFillIcon`. Its label and icon now match the desktop navigation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
