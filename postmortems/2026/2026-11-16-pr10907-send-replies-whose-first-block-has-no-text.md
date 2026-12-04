---
pr: 10907
title: "fix(email): send replies whose first block has no text"
date: 2026-11-16
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/durable-send-composer.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/prepare-email-body.test.ts"
  - "apps/web/src/features/email-compose/primitives/prepare-email-body.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/send-readiness.ts"
  - "docs/architecture/email.md"
severity: user-facing
source: backfilled
---

# fix(email): send replies whose first block has no text

[#10907](https://github.com/macro-inc/macro/pull/10907), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

Some replies could not be sent from the web app. Every press of Send showed
"Failed to send email", nothing reached the server, and the reply was never
saved as a draft. Production logs show the same client error
(`Draft identity is required to queue a send`) for several users a week since
the durable outbox shipped (#8386).

The composers decided whether a draft had content from the text of the
body's first top-level block only (`parsed.body.firstChild?.textContent`). A
reply that opened with an image, or with an empty line before a list or
heading, counted as empty. Its pre-send save was skipped, so it never got
draft ids, and the outbox send threw. Before #8386 a send without a draft id
still went out over REST, so the check was harmless.

## Fix

```
Send → collectDraft → hasDraftContent ─ empty? ─ yes → no save, no draft ids
                                         │              → refused: nothing to send
                                         no → save (mints ids) → outbox send
```

`hasDraftContent` now gets `hasWrittenContent` from `prepareEmailBodyFromHtml`:
true when any top-level block outside the quoted thread holds text or media.
The quoted thread (`.macro_quote`) and the free-plan watermark don't count.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/durable-send-composer.test.ts`
- `apps/web/src/features/email-compose/primitives/prepare-email-body.test.ts`

## Prior art

_not recorded_
