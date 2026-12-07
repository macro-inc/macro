---
pr: 13693
title: "fix(email): keep a sent reply shown when the outbox drops it early"
date: 2026-12-04
area: "email"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-thread/primitives/optimistic-send.test.ts"
  - "apps/web/src/lib/queries/email/queued-sends.test.ts"
  - "apps/web/src/lib/queries/email/queued-sends.ts"
  - "apps/web/src/lib/queries/email/send-queue.ts"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
  - "postmortems/2026/2026-12-04-pr13693-keep-a-sent-reply-shown-when-the-outbox-drops-it-early.md"
severity: user-facing
source: written
---

# fix(email): keep a sent reply shown when the outbox drops it early

[#13693](https://github.com/macro-inc/macro/pull/13693).

## Symptom

After a reload, a reply you had just sent could vanish from its open thread for
several seconds and then come back.

## Root cause

The thread shows a stand-in for a sent reply from the outbox until a thread
read shows the server's copy, and keeps one that leaves the outbox only if it
last saw it delivered. The app drops a send from the queue once it is
delivered, and can deliver and drop it between two reads of a page's outbox
snapshot (`queued-sends.ts`), which is likely right after a reload when another
tab or the recovered dispatcher delivers it. The thread then saw the send leave
undelivered and dropped the stand-in as if it had been undone.

The gap lasted until a thread read was applied. The GraphQL cache discards a
query answer that was in flight when any mutation was acknowledged, and an open
thread fires two of its own (marking itself and its notifications seen), so the
first answers that held the reply were discarded and read again.

## Fix

The outbox snapshot keeps a send it listed that left the queue before it was
read delivered, and asks the server once how it ended. A delivered send is
listed once more as delivered under the server's message id, so the thread
keeps its stand-in until a read shows that copy; any other ending, or a failed
check, drops it as before. The listing rule (`emailSendListed`) is shared by the
outbox and the departure check. The cache's discard rule is left for a separate
change: narrowing it touches every query in the app.

## How it was found

A dev reproduction reloaded a thread at different moments after sending
replies, logging every GraphQL read and mutation with the message ids each
thread read returned. Every server answer held the reply. The one run where it
vanished was a reload at the moment the server marked it sent: the stand-in
showed, went away 60 ms later as the send left the queue, and the reply came
back almost 5 s later after two discarded reads.

## Prevention

`queued-sends.test.ts` drops a send from the queue before the page reads it
delivered and requires the snapshot to keep listing it until the status check
answers, then once more as delivered; it fails on the old snapshot. Other cases
cover the undone, unknown and unreadable endings, and sends the outbox never
lists. `optimistic-send.test.ts` covers the thread keeping one sent reply
through that sequence when the read misses it. The email agent guide asks for a
reload at the moment of delivery.

## Prior art

- [#13438](https://github.com/macro-inc/macro/pull/13438): tied a sent reply's stand-in to the server's copy showing in a read; this keeps the stand-in when the outbox drops a send it never read delivered.
- [#9507](https://github.com/macro-inc/macro/pull/9507): added the cache rule that discards answers in flight across a write; relaxing it must not let stale lists back in.
- [#13357](https://github.com/macro-inc/macro/pull/13357): keeps replies sent in a row in send order until they are sent.
- [#13207](https://github.com/macro-inc/macro/pull/13207): keeps an open thread steady as new mail arrives; opening a thread writes that it was seen.
- [#13331](https://github.com/macro-inc/macro/pull/13331), [#13234](https://github.com/macro-inc/macro/pull/13234), [#13074](https://github.com/macro-inc/macro/pull/13074): hold an optimistic state until the matching write confirms, rather than until the local queue changes.

Pattern: a local queue that forgets an item once it is done can forget it
before a reader saw it done; the reader must ask how it ended rather than read
its absence as undone.
