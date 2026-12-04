---
pr: 12102
title: "fix(email): cut long subjects by one rule everywhere"
date: 2026-11-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/components/compose-subject-field.tsx"
  - "apps/web/src/features/email-compose/views/reply-envelope.tsx"
  - "apps/web/src/features/email-thread/components/email-thread-title.tsx"
  - "apps/web/src/features/email-view/views/email-detail.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "apps/web/src/lib/i18n/locales/en/email-thread.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/organise.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/states-organise-title.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): cut long subjects by one rule everywhere

[#12102](https://github.com/macro-inc/macro/pull/12102), merged 2026-11-25.

## Symptom

Long email subjects could occupy much of the open thread and wrap across many lines in a mention. Single-line compose fields could clip without an ellipsis.

## Root cause

Thread, chip, and compose components used different overflow rules, and the thread title had no line limit.

## Fix

`email-thread-title.tsx` clamps the thread title to three lines and offers Show full subject when needed. Mention and compose surfaces apply the appropriate single-line ellipsis treatment.

## How it was found

_not recorded_

## Prevention

`apps/web/tests/email-e2e/states-organise-title.spec.ts` covers the thread title.

## Prior art

None found.
