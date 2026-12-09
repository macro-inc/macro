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
source: enriched
---

# fix(sdk): restore the Channel class description

[#11603](https://github.com/macro-inc/macro/pull/11603), merged 2026-11-20.

## Symptom

The SDK docs and code-mode Channels index omitted the Channel class description.

## Root cause

The new notification settings type was inserted between the class and its doc comment.

## Fix

`packages/sdk/src/entities/channels/channel.ts` puts the description directly on `Channel`. The settings type retains its own description.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#11292](https://github.com/macro-inc/macro/pull/11292): introduced the type that displaced the class comment.
