---
pr: 11384
title: "fix(email): include Outlook invitations in Mail filters"
date: 2026-11-19
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/email-view/queries/use-focus-email-source.test.ts"
  - "apps/web/src/lib/queries/email/focus-mapping.test.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ways-list1-filters.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): include Outlook invitations in Mail filters

[#11384](https://github.com/macro-inc/macro/pull/11384), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Mail's Calendar invite filter drops Outlook meeting requests delivered as
calendar parts. The server returns the matching thread and the existing
calendar fact. The local filter reads the attachment flag, which is empty for
these invitations.

The Outlook browser regression reproduced the empty list in 96/96 attempts on `616f3d087b139f342f06111681aaadc4688b93ed` and passed in 96/96 attempts on `9b04de5c10e86306d7528a9a2792f312643176d2`. Gmail passing on baseline is expected because its invitation has a calendar attachment.

| Bundle | Passed | Empty at the Outlook assertion |
| --- | ---: | ---: |
| Baseline | 0/96 | 96/96 |
| Candidate | 96/96 | 0/96 |

Both batches used the fleet service build `616f3d087b139f342f06111681aaadc4688b93ed`. They ran on two workers with no retries or trace/video recording.

```bash
FLEET=~/.cache/email-fix-medium
SCRATCH=$FLEET/efm-list
for phase in before after; do
  dist=$FLEET/main/dist
  if [ "$phase" = after ]; then dist=$SCRATCH/outlook-invite-dist; fi
  run=outlook-invite-$phase-repeat
  "$FLEET/tools/e2e" 2 "$SCRATCH/$run.log" \
    EMAIL_E2E_STACK_POOL=0 EMAIL_E2E_DIST="$dist" \
    EMAIL_E2E_COVERAGE_DIR="$SCRATCH/$run-ledger" EFM_ARTIFACTS="$SCRATCH/$run" \
    -- --config "$SCRATCH/playwright.config.ts" ways-list1-filters.spec.ts \
    --grep 'an Outlook inbox.*Has Calendar invite lists the invitation and nothing else' \
    --repeat-each 96 --retries 0
done
```

## Fix

- Carry the existing calendar fact through the GraphQL Soup row mapper and
  use it alongside calendar attachments in the shared Mail row transformer.
  A thread also counts when its only invitation is in the user’s draft.
- Cover filtering and clearing in Inbox and Focus with a meeting invitation
  and an ordinary message. Focus mapper tests cover saved and draft parts.
- Remove the Outlook known-bug marker and expand the Has filter proof row.

Created with Codex.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/queries/use-focus-email-source.test.ts`
- `apps/web/src/lib/queries/email/focus-mapping.test.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/ways-list1-filters.spec.ts`

## Prior art

_not recorded_
