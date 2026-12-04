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
source: enriched
---

# fix(comments): remove extra space below the new-comment composer

[#6865](https://github.com/macro-inc/macro/pull/6865), merged 2026-09-23.

## Symptom

A new comment card in the document margin had an extra 16-pixel gap beneath its composer.

## Root cause

The flat `ChannelInput` inherited the reply mode's `mb-4` margin from `Input.Root` despite already being inside a padded card.

## Fix

Set `mb-0` on the root only for flat composers. Regular inline replies retain their spacing.

## How it was found

_not recorded_

## Prevention

`channel/Input/tests/input-slots.test.tsx` compares the margin on flat and ordinary reply inputs.

## Prior art

None found.
