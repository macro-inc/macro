---
pr: 9995
title: "fix(calls): hide the Android lock-screen prompt once access is granted"
date: 2026-11-06
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/FullScreenCallPrompt.tsx"
  - "apps/web/src/features/channel/Call/tests/full-screen-call-prompt.test.tsx"
  - "docs/agent-guide/calls.md"
  - "docs/development/android.md"
severity: user-facing
source: backfilled
---

# fix(calls): hide the Android lock-screen prompt once access is granted

[#9995](https://github.com/macro-inc/macro/pull/9995), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

On Android 14+, the **Show Calls on Your Lock Screen** prompt stays up after the user taps **Allow** and grants full-screen notifications in Settings. It goes away only on the next cold start, so users tap **Allow** again and again.

The prompt checks access once on mount, then again on window `focus`, expecting focus to fire when the user comes back from Settings. The Android WebView never fires it there. In production traces from the last two weeks, every Android session ran `call.full_screen_intent.check` exactly once (the mount check). Sessions that opened Settings two or three times never got a second check.

On an Android 16 emulator, a WebView running the same flow (Allow → Settings → toggle → Back) gets `visibilitychange` hidden and then visible. It gets no window `blur` or `focus`, and `document.hasFocus()` stays true the whole time. `NotificationManager.canUseFullScreenIntent()` already reports the new value when the page becomes visible again.

## Fix

- `FullScreenCallPrompt.tsx`: re-check access when `document` turns visible instead of on window `focus`. A grant unmounts the toast. Coming back without granting keeps it, with **Allow** and **Dismiss**, and nothing reopens Settings by itself.
- The check span records `call.full_screen_intent.trigger` (`mount` / `resume`), so traces show the check on return.
- Tests drive leaving for Settings and coming back through `visibilitychange`, for both a grant and a refusal. They also cover a later launch with access granted.
- Docs: the return check, and the button is **Dismiss**, not **Hide**.

This is frontend-only and ships in the web bundle. There's no native change and no new Tauri command, so no Play release is needed.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Call/tests/full-screen-call-prompt.test.tsx`

## Prior art

_not recorded_
