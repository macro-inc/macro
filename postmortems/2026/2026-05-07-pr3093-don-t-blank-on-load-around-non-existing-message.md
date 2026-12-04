---
pr: 3093
title: "fix(channels): don't blank on load_around non existing message"
date: 2026-05-07
area: "channels"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/queries/channel/channel-messages.ts"
  - "js/app/packages/queries/channel/tests/channel-messages.test.ts"
severity: user-facing
source: backfilled
---

# fix(channels): don't blank on load_around non existing message

[#3093](https://github.com/macro-inc/macro/pull/3093), merged 2026-05-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- prevents notifications for deleted messages to take you to a blank screen

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/queries/channel/tests/channel-messages.test.ts`

## Prior art

_not recorded_
