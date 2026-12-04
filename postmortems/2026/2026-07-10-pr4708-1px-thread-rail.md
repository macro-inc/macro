---
pr: 4708
title: "fix(channels): 1px thread rail"
date: 2026-07-10
area: "channels"
crates: []
paths:
  - "js/app/packages/channel/Message/MessageFlag.tsx"
  - "js/app/packages/channel/Thread/ThreadCollapsedIndicator.tsx"
  - "js/app/packages/channel/Thread/ThreadRail.tsx"
  - "js/app/packages/channel/Thread/ThreadReplyButton.tsx"
severity: user-facing
source: enriched
---

# fix(channels): 1px thread rail

[#4708](https://github.com/macro-inc/macro/pull/4708), merged 2026-07-10.

## Symptom

Channel thread rails and related outlines rendered at an unintended thickness.

## Root cause

`ThreadRail.tsx` and the message flag, thread indicator, and reply button used implicit border and ring widths.

## Fix

The rail and flag specify one-pixel borders in `ThreadRail.tsx` and `MessageFlag.tsx`. `ThreadCollapsedIndicator.tsx` and `ThreadReplyButton.tsx` specify one-pixel rings to match.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3129](https://github.com/macro-inc/macro/pull/3129): Earlier styling work on the same thread rails and message flags.
