---
pr: 3067
title: "fix[channels]: scroll thread reply input into view"
date: 2026-05-06
area: "unknown"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/channel/Channel/thread-manager.ts"
  - "js/app/packages/channel/scroll-utils.ts"
severity: user-facing
source: enriched
---

# fix[channels]: scroll thread reply input into view

[#3067](https://github.com/macro-inc/macro/pull/3067), merged 2026-05-06.

## Symptom

Opening a reply input from the thread reply button did not scroll it into view.

## Root cause

The animation-frame scroll was in the channel hover action callback, so the thread button did not run it.

## Fix

Schedule `scrollIntoView` in `createThreadManager` whenever the reply input is opened. Remove the redundant viewport checks from `scroll-utils.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2100](https://github.com/macro-inc/macro/pull/2100): It addressed scrolling to mounted replies in the same channel thread UI.
