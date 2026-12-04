---
pr: 13335
title: "fix(email): keep a reply box open on your sent reply while you type"
date: 2026-12-03
area: "email"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/email.mdx"
  - "apps/web/src/features/block-email/browser-test/sent-reply.browser.e2e.ts"
  - "apps/web/src/features/block-email/browser-test/sent-reply.html"
  - "apps/web/src/features/block-email/browser-test/sent-reply.tsx"
  - "apps/web/src/features/block-email/browser-test/thread-fixture.tsx"
  - "apps/web/src/features/email-compose/context/email-form-inputs.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-undo-restoration.test.ts"
  - "apps/web/src/features/email-compose/tests/reply.ts"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.test.ts"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.ts"
  - "apps/web/src/features/email-thread/primitives/thread-navigation.ts"
  - "apps/web/src/features/email-thread/views/message-container.tsx"
  - "apps/web/src/features/email-thread/views/message-list.tsx"
  - "apps/web/src/features/email-thread/views/mobile-email-compose.tsx"
  - "apps/web/src/features/email-thread/views/thread-reply-input.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): keep a reply box open on your sent reply while you type

[#13335](https://github.com/macro-inc/macro/pull/13335), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Two things went wrong when you replied to your own just-sent reply in an open email thread:

- A reply you send shows in the thread at once under the draft's client-side id, and the server's copy later takes its place under the server's id. The message list and the reply box were keyed by message id, so that swap remounted the card. A reply box you had opened on the sent reply closed or came back empty, and the next keys you typed went to the thread's shortcuts.
- Sending folds the card above the new reply, which unmounts that card's composer before the send is accepted. Once accepted, that unmounted composer still moved focus to the sent card and scrolled to it. A reply box opened in the meantime lost the keyboard.

## Fix

The thread already keeps each send's ids together (`source.sends()`: the draft's handles, then the server's id) and the order in which it first showed each message (`firstShown().seen`). A card's identity is now the first of its send's ids that the thread showed:

```
send ids:      [handle, server-id]
first shown:   handle                      -> card key = handle
server copy:   server-id replaces handle   -> card key = handle (same card, same reply box)
```

`messages.cardKey(message)` keys the list and the reply box. A send undone and sent again shares an id with the first send, so their id groups merge and the message keeps one card. If both copies of one send ever show at once, the copy under the shared key keeps it and the other gets a key of its own, so no two cards share a key in any sort order.

A reply, a reply request or focus attached to an id follows it through `messages.shownAs(id)`: the id itself while it shows, otherwise the shown copy of the same single send that holds its card key. `messages.sameMessage(attached, shown)` replaces `===` wherever a reply target is compared with a card. Matching within one send means a box opened on a reply's client handle stays closed when that reply is undone and sent again, since the handle never shows again. A box opened on the server's copy comes back with the resent reply, which first shows under that same id. Matching only the key holder keeps a second box off the other copy while both show. The focused card's id follows it to the server's copy, so the keys that act on the focused card keep working after the swap.

The reply box that survives the swap must also stop naming the first copy. The composer read its target once, so its saves and send kept the client handle, which the server does not resolve as a reply target. The thread's reply session now passes the id its own card shows (`replyTargetId`), and the composer saves and sends to it. During disposal, the props can already point at another card, and the composer keeps the id it opened with.

For the focus problem, the composer notes when it unmounts. An unmounted composer whose send is then accepted still closes its card's reply and refetches the thread, but it leaves focus and scroll alone while an editable field has focus.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-email/browser-test/sent-reply.browser.e2e.ts`
- `apps/web/src/features/block-email/browser-test/sent-reply.html`
- `apps/web/src/features/block-email/browser-test/sent-reply.tsx`
- `apps/web/src/features/block-email/browser-test/thread-fixture.tsx`
- `apps/web/src/features/email-compose/primitives/reply-undo-restoration.test.ts`
- `apps/web/src/features/email-compose/tests/reply.ts`
- `apps/web/src/features/email-thread/primitives/email-thread-state.test.ts`

## Prior art

_not recorded_
