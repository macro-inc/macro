---
pr: 11379
title: "fix(email): reopen scheduled replies without a false notice"
date: 2026-11-19
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/send-schedule.test.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/states-send2-undo.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): reopen scheduled replies without a false notice

[#11379](https://github.com/macro-inc/macro/pull/11379), merged 2026-11-19.

## Symptom

Undo reopened a scheduled reply but said a newer reply had been kept even when nothing
new was typed.

## Root cause

 `createReplyComposer` kept `hasLocalChanges` set after the first schedule saved those
edits. Undo misclassified the original text as newer.

## Fix

`apps/web/src/features/email-compose/primitives/reply-composer.ts` clears the edit flag
when initial scheduling succeeds. Edits made during cancellation can still protect the
current reply.

## How it was found

Repeated browser runs against the previous revision failed the notice assertion.

## Prevention

`apps/web/src/features/email-compose/primitives/send-schedule.test.ts` distinguishes
original edits from edits made during cancellation.
`apps/web/tests/email-e2e/states-send2-undo.spec.ts` checks that Undo restores editable
text and shows the cancellation notice.

## Prior art

- [#8608](https://github.com/macro-inc/macro/pull/8608): Also changes draft identity during schedule Undo.
