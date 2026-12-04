---
pr: 2910
title: "fix[mobile]: blur channel, chat, email inputs on touch outside input"
date: 2026-04-27
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/channel/Input/Root.tsx"
  - "js/app/packages/core/component/AI/component/input/ChatInput.tsx"
  - "js/app/packages/core/mobile/useTouchOutsideToDismissKeyboard.ts"
severity: user-facing
source: enriched
---

# fix[mobile]: blur channel, chat, email inputs on touch outside input

[#2910](https://github.com/macro-inc/macro/pull/2910), merged 2026-04-27.

## Symptom

Tapping outside a channel, AI chat, or email composer on mobile could leave its keyboard open.

## Root cause

Those composer roots lacked a shared touch handler that checked whether the focused editor was inside and the touch was outside.

## Fix

Add `useTouchOutsideToDismissKeyboard.ts` and attach it to the three composer containers. When the mobile keyboard is visible, an outside touch moves focus out of the editor, and the hook removes its listener on cleanup.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
