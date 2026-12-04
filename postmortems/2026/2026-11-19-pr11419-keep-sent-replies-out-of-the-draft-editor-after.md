---
pr: 11419
title: "fix(email): keep sent replies out of the draft editor after reload"
date: 2026-11-19
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/queries/thread-source.ts"
  - "apps/web/src/lib/queries/email/local-draft-source.ts"
  - "apps/web/src/lib/queries/email/local-draft-store.test.ts"
  - "apps/web/src/lib/queries/email/local-draft-store.ts"
  - "apps/web/src/lib/queries/email/local-drafts.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/send.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/send-delivery.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): keep sent replies out of the draft editor after reload

[#11419](https://github.com/macro-inc/macro/pull/11419), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

A reply can reach the provider while the browser loses the send response.
After reload, the thread shows the sent reply and reopens its old draft
editor. The send request and working copy use a client ID. The thread
and confirmed send use a different server ID, so the editor retains the
local copy even after the send settles.

## Fix

- Read reply working copies and send reservations in one IndexedDB
  transaction when the thread discovers its drafts. A reserved reply
  stays with the outbox. Cancellation restores the editable draft.
- Enable the Gmail and Outlook regression that reloads after a lost
  response, checks the sent reply appears once, and verifies the reply
  editor stays closed. Record the result in the coverage ledger.

Each batch ran 48 cases per provider with two Chromium workers and no
automatic retries. On main's bundle (`eff0d49b31f`), 58 of 96 attempts
failed at the closed-editor assertion, 27 passed, and 11 stopped earlier.
On the fixed bundle (`f235f18941b`) with the promoted test at
`43368616053`, all 96 passed.

Created with GPT-6.2 Sol in Codex.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/email/local-draft-store.test.ts`
- `apps/web/tests/email-e2e/ledger/manifest/send.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/send-delivery.spec.ts`

## Prior art

_not recorded_
