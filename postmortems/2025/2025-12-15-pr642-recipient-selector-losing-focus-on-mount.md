---
pr: 642
title: "fix(email): Recipient selector losing focus on mount"
date: 2025-12-15
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/core/email-link/index.ts"
  - "js/app/packages/core/util/createControlledOpenSignal.ts"
severity: user-facing
source: backfilled
---

# fix(email): Recipient selector losing focus on mount

[#642](https://github.com/macro-inc/macro/pull/642), merged 2025-12-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When going from the unified list view to composing an email, the recipient selector would briefly receive focus and then immediately lose it. This was caused by a `Suspense` issue which was triggered by the `useEmailLinks` hook that was reading query data inside of a memo to provide a value for `status` (now renamed to `isConnected`) AND by the logic in `createControlledOpenSignal` that tries to focus the previously in focus element when setting the value to false. The problem with the latter is that it will try to focus an element that is no longer there when we transition to a different view like the email compose view and thus trigger cause the element on the new view which should have focus, to lose it.

Reading a resource inside of a memo will immediately cause the nearest `Suspense` above the memo to be triggered because memos are not lazy in Solid 1.0.

This also fixes issues with other inputs in blocks not receiving focus when going through the create menu

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
