---
pr: 7272
title: "fix(android): keep login banner above system navigation"
date: 2026-09-30
area: "android"
crates:
  - "web"
paths:
  - "apps/web/src/features/auth/banner/Banner.tsx"
  - "docs/AGENT_GUIDE/login.md"
severity: user-facing
source: enriched
---

# fix(android): keep login banner above system navigation

[#7272](https://github.com/macro-inc/macro/pull/7272), merged 2026-09-30.

## Symptom

Android's system navigation bar could cover the signed-out Login and Sign Up buttons.

## Root cause

`Banner.tsx` fixed the mobile banner at the bottom of the viewport without applying the native safe-area inset.

## Fix

The mobile banner uses `--safe-bottom` for its bottom offset. The buttons sit above the system navigation area.

## How it was found

_not recorded_

## Prevention

`docs/AGENT_GUIDE/login.md` adds a manual check for both Android navigation modes.

## Prior art

- [#7237](https://github.com/macro-inc/macro/pull/7237): provided Android's native inset reporting.
