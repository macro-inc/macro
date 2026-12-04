---
pr: 5442
title: "fix(channel): task mode switch morph broken"
date: 2026-08-05
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/channel/Input/TaskModeChannelInput.tsx"
  - "apps/web/src/features/channel/Input/tests/task-mode.test.tsx"
severity: user-facing
source: enriched
---

# fix(channel): task mode switch morph broken

[#5442](https://github.com/macro-inc/macro/pull/5442), merged 2026-08-05.

## Symptom

Switching a channel input into task mode broke the transition animation.

## Root cause

The task composer was lazy-loaded inside `ChannelInput.tsx`, so the mode change could occur before that composer was ready.

## Fix

Give the full channel its own `TaskModeChannelInput.tsx` wrapper to manage task loading and mode state. Keep the base input message-only and use the wrapper in `Channel.tsx`.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Input/tests/task-mode.test.tsx` covers the message-only base and task toggle at the normal input width.

## Prior art

- [#5433](https://github.com/macro-inc/macro/pull/5433): Introduced the lazy loading associated with the regression.
