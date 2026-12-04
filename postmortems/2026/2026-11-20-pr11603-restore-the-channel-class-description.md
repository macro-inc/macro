---
pr: 11603
title: "fix(sdk): restore the Channel class description"
date: 2026-11-20
area: "sdk"
crates:
  - "sdk"
paths:
  - "packages/sdk/src/entities/channels/channel.ts"
severity: user-facing
source: backfilled
---

# fix(sdk): restore the Channel class description

[#11603](https://github.com/macro-inc/macro/pull/11603), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

#11292 put the new `ChannelNotificationSettings` type between the `Channel`
class and its `/** A channel. */` comment. The class lost its description in
the SDK docs and in code mode's channels index, and the type carried two doc
comments.

## Fix

- `packages/sdk/src/entities/channels/channel.ts`: the comment is back on
  `class Channel`; the type keeps only its own comment. No signatures change,
  and nothing generated is committed for it.
- The channels index now reads `### Channel` / `A channel.` again. The routed
  budget test (`the_attached_skill_leaves_byte_budgets_to_the_entities`, after
  #11536) still passes: its routines, tasks and channels prompt is 34,133 bytes
  against the 48 KiB cap.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
