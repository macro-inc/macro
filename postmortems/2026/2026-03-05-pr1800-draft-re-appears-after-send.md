---
pr: 1800
title: "fix(email): Draft re-appears after send"
date: 2026-03-05
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
severity: user-facing
source: backfilled
---

# fix(email): Draft re-appears after send

[#1800](https://github.com/macro-inc/macro/pull/1800), merged 2026-03-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **Fix draft re-appearing after send**: After sending a reply, navigating away from the thread, and coming back, the compose box would incorrectly restore the sent message as an active draft. This was caused by the undo-send snapshot (`undoReplySnapshot`) persisting at module level and being auto-restored on remount.
- **Ensure draft is always saved before send**: Previously, if the user typed a reply and hit send before the 1-second debounce fired, no draft existed on the server, so undo-send had nothing to restore. Now we `await executeSaveDraft()` before sending to guarantee a draft ID always exists.
- **Fix undo-send after navigating away**: The undo toast's `onClick` held a closure over the old component instance, so clicking undo after navigating away and back would unsend the message but fail to restore the compose box. Introduced a module-level `restoreUndoCallback` that the current component registers, allowing stale closures to reach the live component.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
