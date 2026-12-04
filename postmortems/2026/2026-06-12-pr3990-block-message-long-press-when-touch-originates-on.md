---
pr: 3990
title: "fix: block message long-press when touch originates on an image"
date: 2026-06-12
area: "repo"
crates: []
paths:
  - "js/app/packages/channel/Message/ChannelMessage.tsx"
  - "js/app/packages/core/directive/touchHandler.ts"
severity: user-facing
source: enriched
---

# fix: block message long-press when touch originates on an image

[#3990](https://github.com/macro-inc/macro/pull/3990), merged 2026-06-12.

## Symptom

Long-pressing a channel image on iOS opened both the message action drawer and the
native image callout.

## Root cause

`ChannelMessage` used the shared `touchHandler` on image-originated touches.

## Fix

`js/app/packages/core/directive/touchHandler.ts` accepts selectors that skip touch
handling for matching targets or ancestors.
`js/app/packages/channel/Message/ChannelMessage.tsx` passes `img` so iOS handles the
long press.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
