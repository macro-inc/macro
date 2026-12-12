---
pr: 1192
title: "fix(email-compose): keep a forwarded file removed while its draft saves"
date: 2026-12-12
area: "email"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/email-compose/primitives/attachment-persistence.ts"
  - "apps/web/src/features/email-compose/primitives/attachment-persistence.test.ts"
  - "apps/web/src/lib/queries/email/attachment.ts"
severity: user-facing
source: written
---

# fix(email-compose): keep a forwarded file removed while its draft saves

[#1192](https://github.com/macro-inc/macro-internal/pull/1192).

## Symptom

Taking a forwarded file off a forward (or a reply that carries files) while
the draft was saving either did nothing (the file stayed on the composer,
with a "Failed to remove forwarded attachment" toast) or seemed to work and
then sent the file anyway.

## Root cause

Every draft save adds all of the draft's forwarded files to the server
again, one request per file, from the list it read when the save began
(`createAttachmentPersistence().upload`). The removal was sent independently:

- sent before that save's add of the file reached the server, the server had
  no forwarded row and answered 404, and the durable composer, which hides a
  file only once the server confirms, kept it;
- sent before a later add of the same save, the add put the file back on the
  draft, so Send included it.

## Fix

Forwarded adds and removals go through one ordered queue. A save adds only
files still on the draft when its turn comes, so a file removed while earlier
work ran is not added back, and a removal waits for an add already under way.
Removing a forwarded file the draft does not hold (removed before any save
added it) counts as done, since that is the state the removal asked for.

## How it was found

`attachment-draft.spec.ts` ("a forwarded picture opens from its pill and a
forwarded file taken off is not sent") failed intermittently on main. Its
traces show a DELETE answered 404 while the save's POST was in flight, and in
other runs a DELETE answered 204 followed by POSTs that re-added the file.

## Prevention

`attachment-persistence.test.ts` covers both orders: a removal during an add
waits for it, and a save queued behind a removal does not add the removed
file back. Both fail without the queue.

## Prior art

None found for forwarded files; drafts' uploaded files already serialize
their uploads through `inFlight` in the same module.
