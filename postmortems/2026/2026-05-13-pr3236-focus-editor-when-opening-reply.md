---
pr: 3236
title: "fix(email): focus editor when opening reply"
date: 2026-05-13
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
severity: user-facing
source: backfilled
---

# fix(email): focus editor when opening reply

[#3236](https://github.com/macro-inc/macro/pull/3236), merged 2026-05-13.

## Symptom

_not recorded_

## Root cause

Reply and Reply-all set `form.setShouldFocusInput(true)` and rely on a `createEffect` in `BaseInput` to call `editor()?.focus()`. When the input was freshly mounting (the common case from `BottomReplyButtons` and inline message replies), that effect ran before `MarkdownTextarea` called `captureEditor`, so `editor()` was `undefined`, the focus call was a no-op, and the flag got consumed anyway.

Forward worked because it had a dedicated handler in `setOnReplyTypeApplied`, which benefits from the replay mechanism in `createEmailFormState` (re-fires the callback on attach via `queueMicrotask`).

## Fix

Clicking **Reply** or **Reply all** (from the bottom buttons or a per-message action bar) now puts the cursor straight into the email body, matching the behavior of **Forward** (which already lands focus in the To: field). Before this fix you had to click Reply, then click again inside the textarea to start typing.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
