---
pr: 6865
title: "fix(comments): remove extra space below the new-comment composer"
date: 2026-09-23
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/channel/Input/tests/input-slots.test.tsx"
severity: user-facing
source: backfilled
---

# fix(comments): remove extra space below the new-comment composer

[#6865](https://github.com/macro-inc/macro/pull/6865), merged 2026-09-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The new-comment card in a document's margin hosts a flat `ChannelInput` in reply mode, and `Input.Root` gives every inline reply input an `mb-4` to space it from the channel thread below. Inside the card that margin became an empty 16px band under the composer's action row, on top of the card's own padding. A flat composer now drops the margin; inline reply inputs in channel threads keep it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Input/tests/input-slots.test.tsx`

## Prior art

_not recorded_
