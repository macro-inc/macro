---
pr: 6475
title: "fix(email): resolve a mention's subject from a real message, not a draft"
date: 2026-09-16
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/Block.tsx"
  - "apps/web/src/lib/queries/email/thread-subject.test.ts"
  - "apps/web/src/lib/queries/email/thread-subject.ts"
  - "apps/web/src/lib/queries/preview/fetchers.ts"
severity: user-facing
source: enriched
---

# fix(email): resolve a mention's subject from a real message, not a draft

[#6475](https://github.com/macro-inc/macro/pull/6475), merged 2026-09-16.

## Symptom

An email mention displayed “No Subject” while the opened thread had a subject.

## Root cause

`fetchEmailPreviews` loaded only the newest message. A recent subjectless draft could occupy that slot or be filtered out for a non-owner.

## Fix

Fetch a normal page and use `representativeThreadMessage` to prefer a non-draft with a subject. Reuse the same selection in the email block.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/email/thread-subject.test.ts` covers empty threads, subjectless drafts, selection order, and fallbacks.

## Prior art

- [#6120](https://github.com/macro-inc/macro/pull/6120): It addressed a different way a subjectless message could occupy the first slot.
