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
source: enriched
---

# fix(channels): don't blank on load_around non existing message

[#3093](https://github.com/macro-inc/macro/pull/3093), merged 2026-05-07.

## Symptom

Opening a notification for a deleted channel message could leave a blank screen.

## Root cause

The channel tried to load around a missing message and kept that target on error.

## Fix

Detect missing-message errors in `channel-messages.ts` and skip retrying them. `Channel.tsx` warns the user, clears stale restored state, and resets the target so the latest messages can load.

## How it was found

_not recorded_

## Prevention

Added query retry cases for missing and other errors in `queries/channel/tests/channel-messages.test.ts`.

## Prior art

None found.
