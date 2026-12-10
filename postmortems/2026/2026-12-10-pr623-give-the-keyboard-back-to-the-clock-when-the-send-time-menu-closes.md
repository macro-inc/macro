---
pr: 623
title: "fix(email-compose): give the keyboard back to the clock when the send-time menu closes"
date: 2026-12-10
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/components/date-selector.tsx"
  - "apps/web/src/features/email-compose/components/date-selector.test.tsx"
  - "apps/web/tests/email-e2e/ways-send-schedule.spec.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/send.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
severity: user-facing
source: written
---

# fix(email-compose): give the keyboard back to the clock when the send-time menu closes

[#623](https://github.com/macro-inc/macro-internal/pull/623).

## Symptom

Closing the email composer's send-time menu with Escape left keyboard focus on the page body instead of on the clock that opened it. A keyboard user's next Tab started again from the top of the page. Picking a preset from the keyboard did the same.

## Root cause

The send-time menu is a Kobalte Combobox whose search input lives inside the menu, not in the trigger. When the menu closes, Kobalte's combobox content sends focus to its input. Here that input is inside the closing menu, which unmounts a task later, so focus fell to the body. Nothing in `date-selector.tsx` overrode that default. It predates the send-time menu's recent changes: the selector before #610 fails the same test.

## Fix

The menu's content now handles `onCloseAutoFocus` and focuses the clock if it is still mounted. This is the pattern `TimezoneSelect`, the booking host selector and the CRM company picker use for their searches inside the popup. It leaves focus alone when Kobalte has already marked the close as handled, which it does when Tab or a press put focus on another control. A press outside also turns the return off, so a click on plain content doesn't pull the keyboard back. Opening the menu re-arms it.

## How it was found

The dev check for #610 (MACRO-8993) walked the desktop send-time menu by keyboard. After Escape, the page reported the body as focused.

## Prevention

- `date-selector.test.tsx`: Escape gives the keyboard back to the trigger, which fails on main with focus on the body. A press on plain content outside leaves focus off the trigger, and fails without the press-outside guard. Tab out leaves focus on the next control, and fails without the already-handled check. The tests let the menu's exit animation finish in jsdom and run Kobalte's deferred focus step with fake timers.
- `ways-send-schedule.spec.ts`: in a new message, Escape closes the clock's menu with the keyboard back on the clock and the composer intact, and Enter reopens it. It failed 3 of 3 with the fix reverted, at the clock-focused check (browser run 48534344471), and passed 3 of 3 with it (run 48534352909).

## Prior art

- macro-inc/macro#13787 (`2026-12-04-pr13787-give-the-keyboard-back-to-search-when-escape-closes-its-results.md`): Escape closed a popup holding focus, and focus dropped to the body as the popup unmounted. Focus the owning control explicitly.
- #542 (`2026-12-10-pr542-return-focus-to-pipeline-actions-when-its-dialogs-close.md`): Kobalte returns focus to what held it when the layer opened; if that element is gone, focus goes to the body. Return focus through `onCloseAutoFocus` to an element that is still connected.
- #610 (`2026-12-10-pr610-keep-a-reopened-reply-s-send-time-menu-open-while-its-draft-reloads.md`): the same component. Its Enter-on-trigger path goes through `onOpenChange`, which is also where this fix re-arms the return.
