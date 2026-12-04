---
pr: 4865
title: "fix: mobile channel message sending bug"
date: 2026-07-15
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/SwipableRow.tsx"
  - "apps/web/src/features/block-email/component/EmailContext.tsx"
severity: user-facing
source: backfilled
---

# fix: mobile channel message sending bug

[#4865](https://github.com/macro-inc/macro/pull/4865), merged 2026-07-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Bug caused by reading `prop` narrowed by a `<Show>` in a downstream `onCleanup()`. Also fixed same pattern in `EmailContext.tsx`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
