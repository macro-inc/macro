---
pr: 13459
title: "fix(email): keep thread keys out of an open reply"
date: 2026-12-03
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-email/browser-test/reply-keys.browser.e2e.ts"
  - "apps/web/src/features/block-email/browser-test/reply-keys.html"
  - "apps/web/src/features/block-email/browser-test/reply-keys.tsx"
  - "apps/web/src/features/block-email/browser-test/thread-fixture.tsx"
  - "apps/web/src/features/email-compose/primitives/reply-composer-focus.test.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer-focus.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/features/email-thread/core/thread-keyboard.ts"
  - "apps/web/src/features/email-thread/core/thread-stops.test.ts"
  - "apps/web/src/features/email-thread/core/thread-stops.ts"
  - "apps/web/src/features/email-thread/primitives/thread-navigation.test.ts"
  - "apps/web/src/features/email-thread/primitives/thread-navigation.ts"
  - "apps/web/src/features/email-thread/views/thread-reply-input.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): keep thread keys out of an open reply

[#13459](https://github.com/macro-inc/macro/pull/13459), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

In an open email thread, the keys a reader uses to move around stopped working once a reply was open:

- The first Escape in a reply's text went to the editor library, which blurred the editor and left the keyboard on the page body, where no thread key answers. A second key press was needed to get anywhere.
- N and P stepped onto the open reply's stop, which put the text cursor in it, so the next letter typed into the draft.

## Fix

The reply's editor now takes an Escape that no menu inside it claimed and does what the reply's own Escape already did, once the editor's own key update has finished (reading the draft inside it would commit it early). Leaving the reply, by Escape or by ArrowUp in an empty one, goes through one exit that clears the caret the editor kept, so the next key acts on the thread, and cancels the focus the reply queued for itself as it opened (100 ms after mount), which otherwise took the keyboard back when Escape came first. N, P and the command menu now step over an open reply; only ArrowUp and ArrowDown stop in it.

Where focus lands:

| Case | Result |
| --- | --- |
| Escape in a reply with text | The reply stays open with its draft; focus moves to the message it answers (the selected message, else the one it replies to). |
| Escape in an empty reply | The reply closes and its empty draft is deleted; focus moves to that message. |
| The same two cases in a 390 px wide window | Same as above. On touch devices replies open in the full-screen composer, whose dialog keeps its own Escape (Save Draft or Delete Draft); that is unchanged. |
| Escape with a menu open in the reply (emoji search) | The first Escape closes the menu and focus stays in the reply; the next Escape leaves as above. |
| N or P with a reply open | Focus moves to the next or previous message, past the reply; the draft is untouched. |
| ArrowDown on the message a reply answers | Focus enters the reply, as before. |

The full-screen phone composer keeps its own Escape, which closes it, as before.

## How it was found

_not recorded_

## Prevention

`reply-keys.browser.e2e.ts` (in the block-email browser suite) runs the real thread view, keyboard handling and reply composer. It covers the cases above, plus N and P after new mail lands under a reply. On the code from before this change, all six tests fail. The Escape-with-text case checks the message still has the keyboard once the list settles; with the reply's queued focus left in place it fails 7 runs in 8. The reply box grows a few pixels as it settles after Escape, so the test waits for the list to stop scrolling and resizing before each key. Unit tests cover stepping over the reply's stop and cancelling queued focus.

## Prior art

_not recorded_
