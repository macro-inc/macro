---
pr: 1262
title: "fix(web): record why contact top-ups and local draft listings fail"
date: 2026-12-12
area: "web"
crates:
  - "apps/web"
paths:
  - "apps/web/src/lib/queries/contacts/top-up.test.ts"
  - "apps/web/src/lib/queries/contacts/top-up.ts"
  - "apps/web/src/lib/queries/email/local-draft-source.test.ts"
  - "apps/web/src/lib/queries/email/local-draft-source.ts"
  - "postmortems/2026/2026-12-12-pr1262-record-why-contact-top-ups-and-local-draft-listings-fail.md"
severity: internal
source: written
---

# fix(web): record why contact top-ups and local draft listings fail

[#1262](https://github.com/macro-inc/macro-internal/pull/1262).

## Symptom

The `contacts.top_up` and `email.drafts.discover` web spans failed tens of
thousands of times a week with a fixed message and no cause, so no trace
could say why.

## Root cause

Both caught every error and set a fixed message. Draft discovery also listed
as soon as it was enabled, while `listLocalDrafts` throws until `userInfo`
holds a signed-in user, so a view mounted before the session query answered
always recorded a failure, then listed again on sign-in.

## Fix

Each span records a bounded `error.type` and the error's class or
DOMException name, never its message. A listing before sign-in (`signed_out`)
and a fenced draft session are recorded without failing the span. Discovery
still lists before the session query answers: skipping that listing left
views waiting on drafts that never came.

## How it was found

Production traces: the two spans' error counts, with nothing on them to
diagnose.

## Prevention

Unit tests assert the recorded kind, the error status, and that no message
text reaches the span.

## Prior art

None found for these spans; `2026-10-27-pr8504` built draft discovery's
account-scoped listing.
