---
pr: 5776
title: "fix(share): require cmd+enter to submit the share menu"
date: 2026-08-20
area: "share"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/ForwardToChannel.tsx"
severity: user-facing
source: backfilled
---

# fix(share): require cmd+enter to submit the share menu

[#5776](https://github.com/macro-inc/macro/pull/5776), merged 2026-08-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Pressing Enter in the share menu's optional-message composer shared immediately, so a newline in the message was impossible and stray Enter presses fired off a share. `ForwardToChannel` — used by both the desktop share modal and the mobile share drawer — wired the composer's `onEnter` straight to `handleSubmit()`.

- Drops the `onEnter` override entirely, so a bare Enter falls through to Lexical and inserts a newline.
- Registers `cmd+enter` through the hotkey system instead, the same way the email and task composers bind their submit shortcut. `runWithInputFocused` lets it fire from the composer, the recipient input and the access-level selector alike; the hotkey root listens in the capture phase and returning `true` stops the key before Lexical sees it. Key repeats are swallowed so holding the shortcut sends one share.
- The scope is hosted on a `display: contents` wrapper so it can receive focusin without affecting layout, and is left attached to its parent so the share menu still inherits global hotkeys.
- The Share button now shows a `cmd+enter` badge, matching the other composers.

This also fixes the mobile drawer, where Enter previously submitted on touch keyboards (`ChannelInput` guards this with `isTouchDevice()`; `ForwardToChannel` didn't). Hotkeys are disabled on touch devices, so the drawer's Share button remains the way to submit there.

Most of the diff is re-indentation from the wrapper element — review with whitespace hidden.

https://claude.ai/code/session_01Apzgk5PkM53mbL61bNUbfj

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
