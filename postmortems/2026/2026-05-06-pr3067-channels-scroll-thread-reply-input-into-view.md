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
source: backfilled
---

# fix[channels]: scroll thread reply input into view

[#3067](https://github.com/macro-inc/macro/pull/3067), merged 2026-05-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

We weren't scrolling the reply input into view if it was created via the thread reply button, only if it was created via the hover action button. This centralizes the scrolling into view so that it occurs whenever a thread reply input is created.

Also removes unneeded code paths checking if an element was in view before running `el.scrollIntoView()`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
