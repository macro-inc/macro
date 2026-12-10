---
pr: 509
title: "fix(email-thread): keep a draft deleted mid-save from reopening"
date: 2026-12-10
area: "email-thread"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/core/local-draft.ts"
  - "apps/web/src/features/email-thread/queries/offline-reply.test.ts"
  - "apps/web/src/features/email-thread/queries/thread-source.ts"
  - "apps/web/src/lib/queries/email/local-drafts.ts"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
  - "postmortems/2026/2026-12-10-pr509-keep-a-draft-deleted-mid-save-from-reopening.md"
severity: user-facing
source: written
---

# fix(email-thread): keep a draft deleted mid-save from reopening

[#509](https://github.com/macro-inc/macro-internal/pull/509).

## Symptom

Deleting a Forward or reply draft while its save was still on its way, then reloading, could bring it back. Reopening Forward on that message showed the deleted recipients again, and typing saved a new draft carrying them.

## Root cause

A discard does not stop a save already on the wire. The server still makes the draft, under an ID the working copy never learns, and the queued delete removes it by the draft's handle. After a reload the discard is only requested until the next page's queue takes it over. The thread view still listed a requested copy and hid server drafts only by the IDs its copies knew. It also keeps a draft it has shown when a later snapshot lacks one, so it offered the discarded copy, or the save's server draft, as the message's draft through the delete and after it.

## Fix

`thread-source.ts` treats a copy whose discard is pending as gone. It hides the server drafts that discard deletes: the copy's own and, for a copy without a server ID, any draft no copy knows that answers the same message. They stay hidden until the thread's next snapshot after the copy is forgotten. A hidden draft that snapshot drops stays hidden by ID, so a later read from a lagging replica can't bring it back.

## How it was found

Seen on dev: after deleting a Forward draft, reopening Forward showed the deleted recipient. Reproduced in the draft-sync test harness, where the server kept the save's draft while the working copy, deleting, never learned its ID. Independent reviews of the first fix found the requested state after a reload, the window between the copy being forgotten and the delete's commit, and the stale read after it.

## Prevention

`offline-reply.test.ts` drives the real working-copy store through the thread source and its draft memory. It covers a reply discarded mid-save, with its delete requested or admitted; the copy forgotten before the snapshot drops the draft; and a stale read listing the draft again.

## Prior art

- [#10360](https://github.com/macro-inc/macro/pull/10360) (`postmortems/2026/2026-11-11-pr10360-keep-a-late-save-from-undoing-a-discard.md`): a late save undid a discard in the queue. This is the same race seen from the thread view, where the save still reaches the server.
- [#11316](https://github.com/macro-inc/macro/pull/11316) (`postmortems/2026/2026-11-18-pr11316-drop-a-discarded-draft-from-its-list-as-the.md`): a discard matched the client handle while the cache held the server ID. The same mismatch, here in the thread view with an ID the copy never learns.
