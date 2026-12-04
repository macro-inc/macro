---
pr: 5433
title: "fix: import cycle issue with entity"
date: 2026-08-05
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
severity: user-facing
source: enriched
---

# fix: import cycle issue with entity

[#5433](https://github.com/macro-inc/macro/pull/5433), merged 2026-08-05.

## Symptom

_not recorded_

## Root cause

`ChannelInput.tsx` eagerly imported `TaskComposer` and its entity dependencies. The Markdown thread-rendering path also imports the channel input, completing the cycle.

## Fix

The channel input keeps only a type import and loads `TaskComposer` lazily. A local `Suspense` boundary handles the asynchronous component load.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
