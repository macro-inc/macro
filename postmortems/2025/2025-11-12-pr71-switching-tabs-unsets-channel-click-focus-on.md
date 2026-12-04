---
pr: 71
title: "fix: switching tabs unsets channel click focus on first click"
date: 2025-11-12
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/dock/Dock.tsx"
  - "js/app/packages/app/component/split-layout/SplitLayout.tsx"
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
severity: user-facing
source: backfilled
---

# fix: switching tabs unsets channel click focus on first click

[#71](https://github.com/macro-inc/macro/pull/71), merged 2025-11-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

this was tricky so had claude help out:

 The Problem

  When you switch tabs in Soup (e.g., from "All" to
  "Channels") and then immediately click an item,
  there was a race condition that caused focus to
  briefly jump to the target split and then
  immediately jump back to the Soup panel.

  Why This Happened

  There are two competing focus management systems:

  1. Programmatic Split Activation (from clicking an
   entity):
    - When you click an entity in Soup,
  handle?.activate() is called
    - This programmatically sets activeSplitId to
  the target split (e.g., the channel split)
  2. Focus-Based Split Activation (from the focus
  listener in SplitLayout.tsx):
    - There's a createEffect that listens to
  activeElement changes (line 238-261)
    - When focus changes anywhere in the document,
  it waits 100ms (DEBOUNCE), then calls
  activateFocusedSplit()
    - activateFocusedSplit() checks which split
  panel contains the focused element and activates
  that split

  The Race Condition Sequence

  1. You switch Soup tabs → entity list changes
  2. You click an entity → handle.activate() is
  called → target split becomes active
  3. But, during the click, focus temporarily moves
  to an element in the Soup panel
  4. The focus listener's 100ms debounce timer fires
  5. activateFocusedSplit() sees that focus is in

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/71)._

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
