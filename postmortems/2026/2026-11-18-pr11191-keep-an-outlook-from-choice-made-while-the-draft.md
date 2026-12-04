---
pr: 11191
title: "fix(email-compose): keep an Outlook From choice made while the draft syncs"
date: 2026-11-18
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/draft-transfer.test.ts"
  - "apps/web/src/lib/queries/email/draft.ts"
  - "apps/web/tests/email-e2e/compose-new.spec.ts"
  - "apps/web/tests/email-e2e/ledger/waivers.tsv"
  - "apps/web/tests/email-e2e/ways-compose3-inbox.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email-compose): keep an Outlook From choice made while the draft syncs

[#11191](https://github.com/macro-inc/macro/pull/11191), merged 2026-11-18.

## Symptom

Changing From in an Outlook composer could revert to the original inbox and send from there.

## Root cause

Saving the draft returned before its provider write finished. The move request received a transient 409, which the composer treated as a terminal move failure.

## Fix

`queries/email/draft.ts` waits and retries the same move while the Outlook write remains in flight. The composer preserves the chosen inbox during the retry.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-compose/primitives/draft-transfer.test.ts` and `apps/web/tests/email-e2e/compose-new.spec.ts` cover the inbox move during provider save.

## Prior art

None found.
