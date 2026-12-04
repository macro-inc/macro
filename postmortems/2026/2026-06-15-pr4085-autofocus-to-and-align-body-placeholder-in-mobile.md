---
pr: 4085
title: "fix(email): autofocus To and align body placeholder in mobile compose"
date: 2026-06-15
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/block-email/component/compose/ComposeBody.tsx"
  - "js/app/packages/block-email/component/compose/ComposeRecipients.tsx"
  - "js/app/packages/block-email/constants.ts"
  - "js/app/packages/core/component/RecipientSelector.tsx"
severity: user-facing
source: backfilled
---

# fix(email): autofocus To and align body placeholder in mobile compose

[#4085](https://github.com/macro-inc/macro/pull/4085), merged 2026-06-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Two mobile email-compose nits. The To field now autofocuses when compose opens via the create button: `triggerFocusInput` runs in `runCreateAction('email')` so the iOS keyboard opens within the gesture, then focus transfers to the To input once it mounts (the old `setTimeout` focus never opened the keyboard on iOS). The "Use `@` to reference files" hint is also aligned to the caret instead of sitting ~6px below it.

Verified on the iOS simulator and in Chrome mobile emulation.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
