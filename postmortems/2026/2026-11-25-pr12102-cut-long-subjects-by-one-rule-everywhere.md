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
source: backfilled
---

# fix(email): cut long subjects by one rule everywhere

[#12102](https://github.com/macro-inc/macro/pull/12102), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

A long email subject was cut differently in each place, or not at all. The open
thread's title had no line limit, so a 400-character subject held 6 lines above
the messages on a desktop (8 in a reading pane) and 11 on a phone. An email
mentioned in a message or a task wrapped over 4 to 10 lines. The one-line
subject fields cut the subject with no sign that there was more.

## Fix

One rule, by what the subject is in that place:

| Place | Rule |
| --- | --- |
| Title of an open thread | At most three lines, then an ellipsis and a Show full subject button |
| Row, label, chip, notification | One line with an ellipsis (already so, except the email mention) |
| Subject field | The value is never cut; a one-line field ends in an ellipsis |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/tests/email-e2e/ledger/manifest/organise.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/states-organise-title.spec.ts`

## Prior art

_not recorded_
