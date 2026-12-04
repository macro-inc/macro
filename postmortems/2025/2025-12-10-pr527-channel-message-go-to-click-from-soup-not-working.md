---
pr: 527
title: "fix: channel message go to click from soup not working"
date: 2025-12-10
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/Message/MessageContainer.tsx"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: backfilled
---

# fix: channel message go to click from soup not working

[#527](https://github.com/macro-inc/macro/pull/527), merged 2025-12-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

there is some complicated interplay between the message list height and the virtualizer's own inner height estimations. my guess is the image preview suspense loading affects things, but even if you try to listen for size changes the virtualizer doesn't update its internals.

this fix uses `scrollIntoView` api on the target element. i also ensure that the active target highlight starts after the element is scrolled into view so that it doesn't flash too quickly for an older message. also do a bunch of code cleanup.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
