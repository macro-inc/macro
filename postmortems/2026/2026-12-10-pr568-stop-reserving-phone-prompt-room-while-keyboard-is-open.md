---
pr: 568
title: "fix(channels): stop reserving phone prompt room while keyboard is open"
date: 2026-12-10
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/docs/mobile-ui-patterns.md"
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Channel/scroll-insets.ts"
  - "apps/web/src/features/channel/Channel/tests/thread-list-scroll.test.ts"
  - "docs/agent-guide/channels.md"
  - "postmortems/2026/2026-12-10-pr568-stop-reserving-phone-prompt-room-while-keyboard-is-open.md"
severity: user-facing
source: written
---

# fix(channels): stop reserving phone prompt room while keyboard is open

[#568](https://github.com/macro-inc/macro-internal/pull/568).

## Symptom

On a phone while a persistent prompt such as **Enable notifications** was showing, opening the keyboard in a long channel and sending a message left a ~220px blank band between the newest message and the composer.

## Root cause

#243 added `mobilePromptReach()` to the channel thread list's bottom inset on touch whenever a phone prompt was showing (`Channel.tsx`). Because `ToastRegion`'s mobile prompt stack is `position: fixed` anchored to the layout viewport bottom, the virtual keyboard covers the prompt while the `--dvh` layout squish lifts `FloatRegionHost` and the composer above the keyboard. The thread list kept reserving `mobilePromptReach()` inside the squished viewport even while `virtualKeyboardVisible()` was true.

## Fix

Extracted `channelScrollInsets()` (`apps/web/src/features/channel/Channel/scroll-insets.ts`) and zeroed out `mobilePromptReach()` whenever `virtualKeyboardVisible()` is true (alongside call panels). Because `ThreadList`, `ScrollToBottomOverlay`, and `UnreadNotificationsOverlay` all derive their bottom clearance from `threadListScrollInsets`, the newest message and bottom overlays sit just above the composer while the keyboard is open and move back clear of the prompt once the keyboard closes.

## How it was found

A phone-width verification walk after #243 merged: opening the composer with the notifications prompt showing and simulating the iOS keyboard shrink left the newest message 220px above the composer.

## Prevention

Unit tests in `apps/web/src/features/channel/Channel/tests/thread-list-scroll.test.ts` drive the real `FloatRegions`, `mobilePromptReach`, and `virtualKeyboardVisible` signals across keyboard open/closed transitions with and without a prompt, plus call panel and desktop cases. `apps/web/docs/mobile-ui-patterns.md` and `docs/agent-guide/channels.md` document that channels drop `mobilePromptReach()` while the virtual keyboard covers the fixed prompt stack.

## Prior art

- [#243](https://github.com/macro-inc/macro-internal/pull/243) `postmortems/2026/2026-12-07-pr243-let-a-channels-latest-messages-scroll-clear-of-the-phone-prompt.md`: added `mobilePromptReach()` to `Channel.tsx`'s thread list end inset and `ScrollToBottomOverlay`, without gating on `virtualKeyboardVisible()`.
- [#13773](https://github.com/macro-inc/macro/pull/13773) `postmortems/2026/2026-12-04-pr13773-let-phone-settings-rows-scroll-out-from-under-the-prompt.md`: introduced `mobilePromptReach` in `ToastRegion` for phone settings pages.
- [#1029](https://github.com/macro-inc/macro/pull/1029) `postmortems/2026/2026-01-15-pr1029-mobile-app-squish.md`: established the `--dvh` app squish and `virtualKeyboardVisible` signal that lift `FloatRegionHost` above the virtual keyboard while fixed overlays remain under it.
