---
pr: 532
title: "fix(email-compose): keep an undone forward a forward when its forwarded message was hidden"
date: 2026-12-10
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/prepare-email-body.ts"
  - "apps/web/src/features/email-compose/primitives/reply-forward-kind.test.ts"
severity: user-facing
source: written
---

# fix(email-compose): keep an undone forward a forward when its forwarded message was hidden

[#532](https://github.com/macro-inc/macro-internal/pull/532).

## Symptom

After the user hid a forward's forwarded message with the quoted-text toggle, sent the forward and pressed Undo, the draft came back as a reply. From then on, including after every reload, it was headed "Replying to" instead of "Forwarding" and its toggle offered "quoted text". Sending it quoted the message as a reply instead of forwarding it.

## Root cause

No draft field records whether a draft is a forward. The composer reads that from the "Forwarded message" header in the body (`restoredReplyType`). A forward sends its forwarded message even while it is hidden, and since macro-inc/macro#8798 an autosaved draft keeps it for exactly this reason. Undo used two other bodies: the send queue's `restoreBodyHtml`, which the server writes back as the draft, and the Undo snapshot's `bodyHtml`. Both were built from the editor alone, "so undo-send restores only what the user wrote". With the forwarded message hidden, the editor had no header, so the restored draft read as a reply. The next autosave then saved it as a reply too.

The bug is older than #506: the new tests fail the same way on the commit before it. The restore body dates from the durable outbox (macro-inc/macro#8386). macro-inc/macro#8798 changed only the draft save path.

## Fix

When a forward's forwarded message is hidden at Send, both Undo bodies now include it, marked so the editor reopens it as the appended thread, the same way a saved draft stores it. The snapshot records the thread as appended and folded, so every restore path reopens the forward with its forwarded message folded and out of view.

## How it was found

The #506 dev check, on a phone. A saved forward reopened with its forwarded message spelled out. The toggle hid it, and Send and Undo followed. A desktop reload of that draft then showed "Replying to". The server's copy of the draft held only the note.

## Prevention

`reply-forward-kind.test.ts` covers a hidden forward's Undo on both restore paths:
- the legacy restore, which checks both bodies and the composer's kind and fold;
- the durable restore, which reloads the draft the server restored from `restoreBodyHtml`.

Both tests send the forward again afterwards and expect exactly one forwarded message. The pattern behind this bug: the reply/forward kind and the appended thread exist only in the body, so every path that writes a body has to build it as the draft save does.

## Prior art

- macro-inc/macro#8798 (`2026-10-30-pr8798-reopen-forwards-as-forwards-and-swap-quoted.md`): it established that a hidden forward's draft keeps its forwarded message, because the header is the only record of the kind. It changed only the save path.
- macro-inc/macro#8610 (`2026-10-23-pr8610-keep-scheduled-replies-visible-and-stop.md`): editor markers do not survive the server's sanitizer. The kind is still detected from the header text, not from markers.
- macro-inc/macro#10150: a draft carrying a quote was sent with the quote twice. The new tests check that a re-send after Undo appends the forwarded message once.
- macro-inc/macro#9280 (`2026-11-01-pr9280-send-forwards-with-nothing-typed-above-the-message.md`): a shared, reply-oriented path missed the forward case. That is the same pattern as here.
- macro-inc/macro#11324 and macro-inc/macro#11405: earlier fixes to the Undo restore path's state.
