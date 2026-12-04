---
pr: 2358
title: "fix(new-channel): input jumping from top to bottom"
date: 2026-04-02
area: "new-channel"
crates: []
paths:
  - "js/app/packages/queries/channel/channel-messages.ts"
severity: user-facing
source: enriched
---

# fix(new-channel): input jumping from top to bottom

[#2358](https://github.com/macro-inc/macro/pull/2358), merged 2026-04-02.

## Symptom

The channel input jumped from the top to the bottom.

## Root cause

_not recorded_

## Fix

In `queries/channel/channel-messages.ts`, the effect that rebuilds the message lookup and index now uses `createRenderEffect`. That runs the update during rendering.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
