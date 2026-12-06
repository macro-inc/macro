---
pr: 14267
title: "fix(email): order forwarded attachment registration and removal"
date: 2026-12-06
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/lib/queries/email/send-draft-lifecycle.test.ts"
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/core/draft-form-attachments.ts"
  - "apps/web/src/features/email-compose/core/local-draft.ts"
  - "apps/web/src/features/email-compose/primitives/attachment-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/attachment-persistence.ts"
  - "apps/web/src/features/email-compose/primitives/attachment-send-handoff.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/email-form-state.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/send-readiness.ts"
  - "apps/web/src/features/email-compose/primitives/send-schedule.test.ts"
  - "docs/agent-guide/email.md"
  - "apps/web/src/lib/queries/email/attachment.test.tsx"
  - "apps/web/src/lib/queries/email/attachment.ts"
  - "apps/web/src/lib/queries/email/draft-queue.test.ts"
  - "apps/web/src/lib/queries/email/draft-queue.ts"
  - "apps/web/src/lib/queries/email/local-draft-store.ts"
  - "apps/web/src/lib/queries/email/local-drafts.test.ts"
  - "apps/web/src/lib/queries/email/local-drafts.ts"
  - "apps/web/src/lib/queries/email/thread-fresh.test.ts"
  - "apps/web/src/lib/queries/email/thread.ts"
  - "apps/web/tests/email-e2e/attachment-draft.spec.ts"
  - "postmortems/2026/2026-12-06-pr14267-forwarded-attachment-writes.md"
severity: user-facing
source: written
---

# fix(email): order forwarded attachment registration and removal

## Symptom

A forwarded attachment could stay in the composer after the user removed it.
Send could also become available while the saved attachment set was changing.

## Root cause

The composer showed forwarded attachments before the draft had registered
them. Registration started after the service acknowledged the draft and
used a separate request for each file. Removal could reach the service
before registration committed. Send could queue the local attachment set
before registration even started, and the service would reject the
unmatched set.

## Fix

Track forwarded registrations from the moment a forward adds files.
Require them to complete before Send. Order registration and removal and
re-read the form at registration time so a later save cannot re-add a
removed file. A missing association is sufficient when removing a file
whose registration has never been confirmed. Replacement drafts register
their own forwarded files. Store each registration receipt and merge pending
local forwards with the saved attachments when reopening. Reconcile a receipt
missing from the cache against the saved draft. Keep the working copy editable
during an outage. Before delivery, verify the saved attachment list and
ask for another Send if verification changes the visible files. Retain
removal intents in the working copy before DELETE. A second composer verifies
those files before delivery, including when removal could not be confirmed.
Removing a file leaves a newer re-add available for registration.

## How it was found

In the browser email trace for run 47586312643, deletion of the menu file
returned 404 while the first registration for that file was in flight.
Run 47517395362 reported an empty recipient mailbox. In a local replay on
main, the same failure followed a send rejection before any forwarded
attachment registration request had run.

## Prevention

The browser attachment test holds the draft save, then holds registration.
It checks Send in each window, removes one file during registration and
verifies the recipient gets only the other file.
Unit tests exercise removal before another composer registers and a second
Send while verification is awaiting the server.

## Prior art

- [#7397](https://github.com/macro-inc/macro/pull/7397) made regular attachment saves wait for earlier uploads that had already assigned IDs. Forwarded registrations were outside that tracking.
