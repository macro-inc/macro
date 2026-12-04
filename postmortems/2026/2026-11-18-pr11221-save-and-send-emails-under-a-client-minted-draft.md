---
pr: 11221
title: "fix(universal-input): save and send emails under a client-minted draft handle"
date: 2026-11-18
area: "universal-input"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/universal-input/actions.test.ts"
  - "apps/web/src/features/universal-input/actions.ts"
  - "apps/web/tests/email-e2e/elsewhere.spec.ts"
  - "apps/web/tests/email-e2e/harness/journeys.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/elsewhere.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ledger/waivers.tsv"
  - "apps/web/tests/email-e2e/ways-elsewhere-create.spec.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(universal-input): save and send emails under a client-minted draft handle

[#11221](https://github.com/macro-inc/macro/pull/11221), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

An email written in the universal input (Cmd+K, content type Email) could be neither saved nor sent. Both **Save as draft** and **Send email** stopped at "Save the draft before sending", and no request reached the email service.

Draft saves go through the GraphQL `SaveEmailDraft`, whose input needs a draft id: the server's id of a saved draft, or a handle the client minted for a new one. The email composer mints a handle. The universal input sent neither, so `composeDraftInput` threw before any request was made. On main, both browser tests for this fail at the first step after the click on both providers, with that alert on screen.

## Fix

```
submission ─► kept draft for (submission id, inbox)?
                 no  ─► mint { kind: minted, handles: { draftId: uuidv7 } }
              ─► SaveEmailDraft(clientHandles)   the service maps the handle to its row
              ─► keep { kind: saved, draftId, threadId } from the response
              ─► SendEmailMessage(db_id, thread_db_id)

failed save         ─► the retry saves under the same handle
failed send         ─► the retry sends the saved draft, without saving it again
another inbox, then ─► delete the saved draft, mint a new one in that inbox
success             ─► the entry goes; the next submission mints anew
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/universal-input/actions.test.ts`
- `apps/web/tests/email-e2e/elsewhere.spec.ts`
- `apps/web/tests/email-e2e/harness/journeys.ts`
- `apps/web/tests/email-e2e/ledger/manifest/elsewhere.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/ledger/waivers.tsv`
- `apps/web/tests/email-e2e/ways-elsewhere-create.spec.ts`

## Prior art

_not recorded_
