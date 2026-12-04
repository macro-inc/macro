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
source: backfilled
---

# fix(email): reopen scheduled replies without a false notice

[#11379](https://github.com/macro-inc/macro/pull/11379), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Undo reopened the original scheduled reply while saying it had kept a newer
reply. The composer still counted the original edits after scheduling had saved
them.

| Browser revision | Failed at the notice assertion | Passed | Chromium interruptions | Other |
| --- | ---: | ---: | ---: | ---: |
| Main `6e9ec8df4ac` | 93 | 0 | 3 | 0 |
| Fix `c4a60040ae5` | 0 | 90 | 6 | 0 |

Main fresh attempts after the Chromium interruptions had 3 notice assertion failures, 0 passes, 0 Chromium interruptions, and 0 other failures.
Fix fresh attempts after the Chromium interruptions had 0 notice assertion failures, 6 passes, 0 Chromium interruptions, and 0 other failures.

## Fix

- Clear the prior edit flag once the initial schedule is confirmed. Edits made
  during cancellation still protect the current reply.
- Promote the browser regression that tries typing into the locked reply, then
  checks the original text is editable and Undo shows the cancellation notice.
- Record the scheduled-reply case under STC-065.

Created with Codex.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/send-schedule.test.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/states-send2-undo.spec.ts`

## Prior art

_not recorded_
