---
pr: 13606
title: "fix(email): move the keyboard off a clicked message once its selection leaves"
date: 2026-12-04
area: "email"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-email/browser-test/thread-fixture.tsx"
  - "apps/web/src/features/block-email/browser-test/thread-selection.browser.e2e.ts"
  - "apps/web/src/features/email-message/components/message-card.tsx"
  - "apps/web/src/features/email-thread/primitives/thread-navigation.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: written
---

# fix(email): move the keyboard off a clicked message once its selection leaves

[#13606](https://github.com/macro-inc/macro/pull/13606), merged 2026-12-04.

## Symptom

In an open email thread on desktop, after a click on a message (or Escape from a reply), the arrows and N/P seemed to do nothing: the clicked message kept its focus outline while the light selection wash moved, so two messages looked selected. Escape that unselected a message left the outline on it, and R then replied under the newest message instead of the one that still looked selected.

## Root cause

The thread tracks its keyboard selection (`focusedId`) separately from DOM focus. A click focuses the card (`tabIndex=0`, `focus-visible` outline). `navigateMessage` handed focus back to the thread only from a focused button, never from a focused card, and Escape's unselect paths cleared the selection without moving focus; its last branch called a plain `blur()`, which left focus on the page body, outside the thread's hotkey scope.

## Fix

`releaseCardFocus` in `thread-navigation.ts` moves focus from a focused card to the thread's container (`host.focusContainer()`) whenever navigation or Escape moves or clears the selection, the precedent arrow navigation already followed for buttons. Escape's last branch returns focus to the container after its blur. Cards carry `data-selected`.

## How it was found

A dev walk of the thread keys after #13459, then a fixture comparison with #13459 reverted, which showed the same behavior, so it was not a regression.

## Prevention

`thread-selection.browser.e2e.ts` asserts that the selected card moves and the thread keeps the keyboard after a click and Up/Down/N/P, after Escape from a reply, and that R after Escape unselects replies under the newest message. The fixture now registers the thread's Enter and Escape as `EmailBlockAdapter` does; without them Escape on a selected message was never exercised in browser tests.

## Prior art

- [#13459](https://github.com/macro-inc/macro/pull/13459) (`postmortems/2026/2026-12-03-pr13459-keep-thread-keys-out-of-an-open-reply.md`): Escape and Up from a reply hand the keyboard to the card it answers; that focused card is what this fix releases once the selection moves on.
- [#13550](https://github.com/macro-inc/macro/pull/13550): the thread fixture needed the global hotkey scope `Layout` attaches; it also lacked the thread's Enter and Escape, added here.
- [#13130](https://github.com/macro-inc/macro/pull/13130) (`postmortems/2026/2026-12-02-pr13130-keep-the-keyboard-where-it-was-after-the-notice-s.md`): focus left on the page body stopped hotkeys; focus has to move to a known owner deliberately.

Pattern: in #13459, #13130 and here, focus stayed on an element that no longer owned the keyboard, and the fix handed it to a known container.
