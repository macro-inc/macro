---
pr: 729
title: "fix(email-thread): keep a saved reply under its message when the message collapses"
date: 2026-12-10
area: "email-thread"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-message/views/email-message.tsx"
  - "apps/web/src/features/email-message/components/message-card.tsx"
  - "apps/web/src/features/email-message/components/message-card.test.tsx"
  - "apps/web/src/features/email-thread/views/message-container.tsx"
  - "apps/web/tests/email-e2e/thread-messages.spec.ts"
  - "apps/web/tests/email-e2e/ways-thread-phone.spec.ts"
  - "apps/web/tests/email-e2e/harness/thread.ts"
severity: user-facing
source: written
---

# fix(email-thread): keep a saved reply under its message when the message collapses

[#729](https://github.com/macro-inc/macro-internal/pull/729).

## Symptom

In a thread on desktop, a message with a saved reply shows the reply box under it. Clicking the message's date, or any plain part of its header, folded the message and the reply box disappeared with it, until the message was opened again. On touch devices the saved reply's Draft row disappeared the same way. `O` and `Escape` fold a message too. The draft itself stayed saved.

## Root cause

The thread keeps a message with a draft expanded (`threadMessageIsExpanded`), but a fold by the reader writes an override (`expandedBodyIds[id] = false`) that beats that rule. `EmailMessageView` rendered everything under the message body, the reply area included, inside its `<Show when={isBodyExpanded()}>`, so a folded message dropped its reply along with its body.

## Fix

`EmailMessageView` takes the reply as its own `reply` slot, rendered inside the card after the expanded/collapsed switch, so it stays mounted across folds. `MessageContainer` keeps the reply under a collapsed message only when the reader folded it: the reply box on desktop, open or saved, and the Draft row on touch devices. A fold the thread makes after a send below the message still closes the composer at once, so the sent reply doesn't move when the composer leaves. The Reply… bar and the touch Draft reply button stay expanded-only. `MessageCard` ignores clicks and Enter inside the reply, and inside menus the reply opens, which render outside the card but whose events Solid routes through it, so typing in the reply never unfolds the message.

## How it was found

The dev check for #623 clicked a message's date while looking for a spot outside the send-time menu, and the reply box under the message disappeared.

## Prevention

- `message-card.test.tsx`: a click or Enter in the reply, or in a menu the reply opened, leaves a collapsed message folded, while a click or Enter on the row expands it. All three fail on main; the menu case also failed on the first version of this fix, which checked only the DOM ancestors.
- `thread-messages.spec.ts`: a reopened thread shows a saved reply; clicking the message's date folds the message and the reply stays with its text, Enter adds a line without unfolding the message, the new text saves, and clicking the folded row expands it with the one reply. `ways-thread-phone.spec.ts`: tapping the date folds the message, the Draft row stays and reopens the composer. With the fix reverted, the desktop test failed 3 of 3 at the reply-visible check and the phone test 2 of 2 at the Draft row check (browser run 48622012168; one more phone run failed earlier, linking its mailbox). Both passed 3 of 3 with the fix (run 48622016510).

## Prior art

- macro-inc/macro#9555 (`2026-11-04-pr9555-open-the-clicked-email-when-clicking-a-sender.md`): portal events bubbled through the component tree to the email row. Here the reply's menus reached the card the same way; check what the real DOM contains, not only `closest`.
- macro-inc/macro#14115 (`2026-12-05-pr14115-keep-a-newer-reply-open-when-undoing-a-send.md`): the desktop reply editor uses the same per-message open state at every position in the thread. This fix keeps that editor mounted across a fold as well.
- #570 (`2026-12-10-pr570-drop-a-replys-draft-card-when-another-tab-deletes-it.md`) and #582 (`2026-12-10-pr582-start-a-new-phone-reply-when-its-draft-was-deleted-in-another-tab.md`): the touch Draft card and the retained draft it reads. The row kept under a folded message is the same `touchDraft`, which still skips drafts discarded on this device.
- macro-inc/macro#13606 (`2026-12-04-pr13606-move-the-keyboard-off-a-clicked-message-once-its-selection-leaves.md`): Escape's selection and focus handling, which this change leaves as it was.
