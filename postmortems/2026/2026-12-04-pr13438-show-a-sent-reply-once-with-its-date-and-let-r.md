---
pr: 13438
title: "fix(email): show a sent reply once with its date, and let R answer it"
date: 2026-12-04
area: "email"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/features/block-email/browser-test/sent-reply.browser.e2e.ts"
  - "apps/web/src/features/block-email/browser-test/sent-reply.tsx"
  - "apps/web/src/features/email-compose/context/email-form-inputs.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer-focus.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-during-send.test.ts"
  - "apps/web/src/features/email-compose/tests/reply.ts"
  - "apps/web/src/features/email-thread/primitives/optimistic-send.test.ts"
  - "apps/web/src/features/email-thread/primitives/optimistic-send.ts"
  - "apps/web/src/features/email-thread/views/thread-reply-input.tsx"
  - "docs/agent-guide/email.md"
  - "postmortems/2026/2026-12-04-pr13438-show-a-sent-reply-once-with-its-date-and-let-r.md"
severity: user-facing
source: written
---

# fix(email): show a sent reply once with its date, and let R answer it

[#13438](https://github.com/macro-inc/macro/pull/13438), merged 2026-12-04.

## Symptom

On desktop, between a reply's Send and its delivery: R pressed in the first
second or so opened nothing; the sent reply could show twice for a moment,
once undated; and it showed no date until the thread was read again. A send
whose operation reported that its delivery could not be confirmed never showed
that notice in the open thread.

## Root cause

The sending editor kept the keyboard while disabled, and a focused
`role="textbox"` counts as editable to the hotkey engine, so R never reached
the thread; a reply request that reached the sending box was consumed and
dropped. A thread read could list the server's held copy before the outbox
knew its id, and nothing tied that copy to the send. The send counted as
confirmed on any non-draft copy, which has no `internal_date_ts` through the
undo window. The outbox lists every send again every few seconds, rebuilding
the stand-in card, which remounted its operation notice and restarted its poll.

## Fix

Send hands the keyboard to the answered message's card before it disables
itself, and back if the send is refused; a reply asked for meanwhile opens on
the sent reply. An unanswered send claims a held copy that is new since it was
shown, from its inbox and replying to the same message, matched one to one. A
send is confirmed only by a delivered copy or one whose operation reports a
problem with the send. The outbox list is compared by content, so a repeat
listing keeps the card.

## How it was found

Timed reproductions in the block-email sent-reply fixture; the outbox repeat by
the email e2e test of a send whose delivery could not be confirmed.

## Prevention

`optimistic-send.test.ts` covers both read orders, the date, an operation's
problem report, the repeated listing and a scheduled reply beside a sending one;
`reply-during-send.test.ts` the handoff and its return; `sent-reply.browser.e2e.ts`
R pressed during a send.

## Prior art

- [#13335](https://github.com/macro-inc/macro/pull/13335): the stable card identity (`cardKey`, `replyTargetId`) this fix keeps when the server's id arrives.
- [#13459](https://github.com/macro-inc/macro/pull/13459): reply exits share `exitToThread` and cancel queued focus; the sending editor was the gap left.
- [#13357](https://github.com/macro-inc/macro/pull/13357): pending sends sort last until the server says when they go out; the same not-yet-delivered rule decides the date here.
- [#13286](https://github.com/macro-inc/macro/pull/13286): a read taken during the undo window can still list the held send; the same lag shows the duplicate here.
- [#11419](https://github.com/macro-inc/macro/pull/11419): a working copy and a sent reply under different ids looked like two messages; reserved replies are matched to the outbox the same way.
- [#13207](https://github.com/macro-inc/macro/pull/13207): cards must stay mounted across refreshes, which the repeated outbox listing broke.

Pattern: one sent reply exists as a device copy, a held copy and a delivered
copy under different ids and times, and each surface that derives identity,
order or confirmation from whichever copy it saw last breaks the same way.
