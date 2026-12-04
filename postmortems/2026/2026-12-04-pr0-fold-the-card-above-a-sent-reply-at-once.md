---
pr: 0
title: "fix(email): fold the card above a sent reply at once"
date: 2026-12-04
area: "email"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/features/block-email/browser-test/sent-reply.browser.e2e.ts"
  - "apps/web/src/features/email-message/components/message-card.tsx"
  - "apps/web/src/features/email-message/components/message-resize-motion.test.ts"
  - "apps/web/src/features/email-message/components/message-resize-motion.ts"
  - "apps/web/src/features/email-message/views/email-message.tsx"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.ts"
  - "apps/web/src/features/email-thread/views/message-container.tsx"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-04-pr0-fold-the-card-above-a-sent-reply-at-once.md"
severity: user-facing
source: written
---

# fix(email): fold the card above a sent reply at once

[#0](https://github.com/macro-inc/macro/pull/0), merged 2026-12-04.

## Symptom

On desktop, clicking the Reply... bar in the first half second after sending a
reply opened nothing; a second click a moment later worked. R pressed at the
same moment worked.

## Root cause

A send folds the cards above the sent reply. The card resize motion
(`createMessageResizeMotion`) treats every height change as one to animate, so
the answered card shrank from its old height (its body and open reply box,
about 320 px) to a folded row over 240 ms. The sent reply's card, with its
Reply... bar, first painted that far below where it stays and slid up; a click
aimed at the bar landed on the empty space it had left.

## Fix

The motion settles at once when a card shrinks as it becomes one of the cards
above a reply sent from here, the same way it settles on a viewport resize. The
reader's own expanding and folding of those cards still animate.

## How it was found

A dev check of the sent-reply fix timed clicks on the bar after Send; a
DOM-level trace then showed the press, release and click all reaching an empty
div while the answered card's height animated.

## Prevention

`sent-reply.browser.e2e.ts` records where the bar is painted for ten frames
after it shows, requires it to stay put, and clicks it there with a raw mouse
click while the send is still held; it fails on the old motion. A unit test in
`message-resize-motion.test.ts` covers the send's fold and the reader's later
toggles.

## Prior art

- [#13438](https://github.com/macro-inc/macro/pull/13438): made R right after Send answer the sent reply; the Reply... bar was the case left open.
- [#13335](https://github.com/macro-inc/macro/pull/13335): keeps the sent reply's card and composer mounted when the server's copy replaces it.
- [#13207](https://github.com/macro-inc/macro/pull/13207): keeps an open thread's layout and fold state steady as new mail arrives.
- [#12939](https://github.com/macro-inc/macro/pull/12939): keeps the composer's shape while a saved draft loads, so nothing moves under the pointer.
- [#8313](https://github.com/macro-inc/macro/pull/8313): introduced the card resize motion this fix narrows.

Pattern: a send changes several cards at once, and anything that animates or
re-derives one of them moves what the reader is about to click.
