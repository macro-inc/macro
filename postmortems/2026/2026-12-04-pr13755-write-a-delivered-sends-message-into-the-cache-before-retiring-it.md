---
pr: 13755
title: "fix(email): write a delivered send's message into the cache before retiring it"
date: 2026-12-04
area: "email"
crates:
  - "cache-core"
  - "docs"
  - "web"
paths:
  - "apps/web/src/lib/queries/email/draft-sync.scenarios.test.ts"
  - "apps/web/src/lib/queries/email/email-send-recovery.ts"
  - "apps/web/src/lib/queries/email/graphql/delivered-send.ts"
  - "apps/web/src/lib/queries/email/tests/draft-sync-queue.ts"
  - "apps/web/src/lib/queries/email/tests/draft-sync-world.ts"
  - "apps/web/src/lib/service-clients/service-storage/email-send.ts"
  - "crates/client/cache-core/tests/email_draft_optimistic.rs"
  - "docs/architecture/email.md"
  - "postmortems/2026/2026-12-04-pr13755-write-a-delivered-sends-message-into-the-cache-before-retiring-it.md"
severity: user-facing
source: written
---

# fix(email): write a delivered send's message into the cache before retiring it

[#13755](https://github.com/macro-inc/macro/pull/13755), merged 2026-12-04.

## Symptom

A reply sent just before leaving Mail (a reload, or closing and reopening the
app) was missing from its thread when the thread was opened again. It appeared
a few seconds later, once the thread's own network read answered (about 4 s
after the first paint on dev).

## Root cause

When the reply was saved as a draft, it was spliced into the cached thread page
as a draft message under its own id, and the thread hides drafts that are being
sent. The outbox learns that a send was delivered through its fetch-only
GraphQL client, which keeps delivery independent of the normalized cache and so
writes nothing there. Recovery then retired the delivered send from the device
journal within seconds. A page opened after that rendered the cached thread,
where the reply was still a draft, and found no send in the journal to stand in
for it. The status answer already carried the full delivered message under the
draft's id; nothing put it in the cache.

## Fix

Before retiring a delivered send, recovery reads its status once more through
the cache client and waits up to 5 s for the answer to be persisted. The
delivered message overwrites the draft record the cached thread page lists, so
the next page shows it as sent from its first paint. Until then the send stays
in the journal, which keeps it visible on a page opened meanwhile, and if the
page that saw the delivery closes first, the next page's recovery repeats the
read. One tab does this per send, under a Web Lock on its id, and each send on
its own, so a slow read holds up neither other sends nor Undo restores. A read
that fails or does not answer in time is recorded on its span, its request is
ended, and the send is retired anyway, so the journal never keeps it.

## How it was found

Reproduced on dev by sending a reply and leaving the page about a second after
delivery: the next page's first render came from the cached thread with the
reply hidden as a draft, and the journal no longer held the send.

## Prevention

A cache engine test writes the status answer over a thread page whose draft
arrived through a committed queued save and reads the page back with the reply sent. Send scenarios
check that the delivered message reaches the cache before the send leaves the
journal, that the send waits for the cache write, that a page closing before
the cache has it leaves the send for the next page, and that a status read or
cache write that never answers does not keep the send. The `email.send.cache`
span records the outcome (`cached`, `not-delivered`, `uncached`, `timeout`,
`stopped`, or an error).

## Prior art

- #13693: kept a departing send in the thread until a read shows its delivered
  copy, but only on the page that saw it leave; this change covers the next
  page from the cache side.
- #13438: a send counts as confirmed only on a delivered copy, matched one to
  one; the delivered record written here is that copy.
- #11419: after a reload, the sent reply and its old draft showed at once
  because the two used different ids; the same draft and sent identity gap.
- #12786: a save pending at send time minted a stray draft record after
  delivery; another way a stale draft outlives its send.
- #13453: work started just before a tab closes must reach durable storage
  first; here the journal holds the send until the cache has its message.
