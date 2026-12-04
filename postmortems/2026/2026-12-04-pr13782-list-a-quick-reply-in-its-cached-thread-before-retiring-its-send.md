---
pr: 13782
title: "fix(email): list a quick reply in its cached thread before retiring its send"
date: 2026-12-04
area: "email"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/lib/queries/email/cache-cleanup.ts"
  - "apps/web/src/lib/queries/email/draft-sync.scenarios.test.ts"
  - "apps/web/src/lib/queries/email/email-send-recovery.ts"
  - "apps/web/src/lib/queries/email/graphql/delivered-send.ts"
  - "apps/web/src/lib/queries/email/graphql/draft.ts"
  - "apps/web/src/lib/queries/email/graphql/thread-page-variables.ts"
  - "apps/web/src/lib/queries/email/graphql/thread.ts"
  - "apps/web/src/lib/queries/email/tests/draft-sync-queue.ts"
  - "apps/web/src/lib/queries/email/tests/draft-sync-server.ts"
  - "apps/web/src/lib/queries/email/tests/draft-sync-world.ts"
  - "docs/architecture/email.md"
  - "postmortems/2026/2026-12-04-pr13782-list-a-quick-reply-in-its-cached-thread-before-retiring-its-send.md"
severity: user-facing
source: written
---

# fix(email): list a quick reply in its cached thread before retiring its send

[#13782](https://github.com/macro-inc/macro/pull/13782), merged 2026-12-04.

## Symptom

After #13755, a reply sent just before leaving Mail could still be missing
from its thread when the thread was opened again. It happened when the reply
was sent before its draft autosaved, which is usual for a quick desktop reply,
and Mail was closed within a few seconds of the send going out. The reply
appeared only once the thread's network read answered, 8 to 35 s later in dev
runs.

## Root cause

#13755 writes the delivered message over the draft a cached thread page
already lists. A reply sent before its draft reached the server is listed by
no cached page: the send bypasses the cache, and the delivered status read
updates the message record but cannot add an entry to a page's `messages`
list. Only a read of the page itself does that. The open thread makes that
read after the send, but if the tab closed before it answered, the outbox had
already retired the send from the device journal, so a reopened thread had
neither the journal stand-in nor a cached page listing the reply.

## Fix

Before retiring a delivered send, recovery now also reads the thread's first
page through the cache client and waits for the answer to persist. It takes
the page's variables from the helper the thread view uses, now shared by the
view, the draft cache patches and the thread refresh, so it writes the entry a
reopened thread reads. An answer the cache drops because a later write
committed is read again, three times at most. The status read and the page
read each keep the existing 5 s budget, which the page's repeated reads share,
and a page closing first leaves the send for the next page, as in #13755.

## How it was found

The dev check of #13755 held every `EmailThreadPage` request of the tab over
CDP and left the page the moment the journal emptied. A reply whose draft was
on the server before Send was shown on reopen from the cache alone. A quick
desktop reply was not, although its delivered status had been written to the
cache.

## Prevention

Send scenarios reply to a delivered message before the reply's draft is saved
and check that the thread page is written under the view's variables, listing
the reply as sent, before the send leaves the journal; that the send waits
for that write; and that a page closing first leaves the send for the next
page. They fail without this change. The `email.send.cache.thread_page` span
records the outcome and the number of reads.

## Prior art

- #13755: wrote the delivered message over a listed draft before retiring the
  send; it covered only a reply already listed, and this change adds the
  case where the page never listed it.
- #13693: a cached answer that predates an acknowledged write is dropped and
  read again, and an open thread makes such writes (marking it seen); the
  page read here retries for the same reason.
- #13438 and #11419: a sent reply has a draft identity and a delivered one,
  stored separately in the journal, the message record and the page list;
  updating one without the others leaves a gap until a thread read.
- #13694, #13732 and #13663: cached list queries do not follow entity writes,
  so the list needs its own write.
