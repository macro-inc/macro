---
pr: 4829
title: "fix(mobile): add back thread reply button"
date: 2026-07-14
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Thread/ChannelThread.tsx"
severity: user-facing
source: enriched
---

# fix(mobile): add back thread reply button

[#4829](https://github.com/macro-inc/macro/pull/4829), merged 2026-07-14.

## Symptom

The channel thread reply button was hidden in unified input mode.

## Root cause

`ChannelThread` required `!isUnifiedInputMode()` in the reply-button visibility condition.

## Fix

`ChannelThread.tsx` removes the unified-mode check. The reply action can appear in either input mode when the remaining conditions pass.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
