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
source: enriched
---

# fix(email): send replies whose first block has no text

[#10907](https://github.com/macro-inc/macro/pull/10907), merged 2026-11-16.

## Symptom

An email reply starting with an image or empty line could show “Failed to send email” without saving a draft.

## Root cause

The composers judged whether the body had content from the first top-level element's text. A valid reply could skip the pre-send save and never get the IDs required by the outbox.

## Fix

`prepare-email-body.ts` detects written content across the entire body and passes that result to both composers. The reply path blocks genuinely empty sends before saving.

## How it was found

Production client logs showed repeated missing draft identity errors from the send queue.

## Prevention

`apps/web/src/features/email-compose/primitives/prepare-email-body.test.ts` and `durable-send-composer.test.ts` cover body detection and sending.

## Prior art

- [#8386](https://github.com/macro-inc/macro/pull/8386): added the durable outbox that requires draft identity.
