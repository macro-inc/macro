---
pr: 11260
title: "fix(desktop): show a load error for a never-loaded Chat list offline"
date: 2026-11-18
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/queries.test.ts"
  - "apps/web/src/features/channels-view/queries.ts"
severity: user-facing
source: enriched
---

# fix(desktop): show a load error for a never-loaded Chat list offline

[#11260](https://github.com/macro-inc/macro/pull/11260), merged 2026-11-18.

## Symptom

An offline Chat view that had never loaded its channel list displayed No conversations yet.

## Root cause

Soup projected an empty cached result while hiding the failed fetch from the channel list source.

## Fix

In `channels-view/queries.ts`, the source surfaces the fetch failure when there is no usable channel list. The view can show a load error instead of an empty state.

## How it was found

A report was reproduced in the native Linux harness.

## Prevention

`channels-view/queries.test.ts` covers channel list failures.

## Prior art

None found.
