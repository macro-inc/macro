---
pr: 11432
title: "fix(email): reconcile replies recreated by a pending save"
date: 2026-11-19
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/tests/reply.ts"
  - "apps/web/src/features/email-compose/views/reply-input.test.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/states-send2-kept.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): reconcile replies recreated by a pending save

[#11432](https://github.com/macro-inc/macro/pull/11432), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

A pending save can reach the service after its reply draft was discarded.
The save stores the newer text under a different server draft ID. The open
composer adopts that ID silently and can still show a file from the deleted
row.

The held-save regression failed at the missing notice in 96/96 baseline cases reaching the assertion on `581012f44a788a61739b571c340e0aab4fcee03a` and passed in 96/96 attempts on `7c3f5ccc439586d870ecb3d0517c8f183db4b6cd`.

| Bundle | Passed | Replacement notice missing |
| --- | ---: | ---: |
| Baseline | 0/96 | 96/96 |
| Candidate | 96/96 | 0/96 |

All batches used services at `581012f44a788a61739b571c340e0aab4fcee03a`, two workers, no retries, and no capture.

```bash
FLEET=~/.cache/email-fix-medium
SCRATCH=$FLEET/efm-list
run() {
  phase=$1
  run=deleted-draft-save-$2
  repeats=$3
  dist=$SCRATCH/deleted-draft-save-base-dist
  if [ "$phase" = after ]; then dist=$SCRATCH/deleted-draft-save-dist; fi
  service=$SCRATCH/deleted-draft-save-base-bin/email_e2e_stacks
  "$FLEET/tools/e2e" 2 "$SCRATCH/$run.log" \
    EMAIL_E2E_STACKS_BIN="$service" EMAIL_E2E_STACK_POOL=0 EMAIL_E2E_DIST="$dist" EFM_RECORD_VIDEO= \
    EMAIL_E2E_COVERAGE_DIR="$SCRATCH/$run-ledger" EFM_ARTIFACTS="$SCRATCH/$run" \
    -- --config "$SCRATCH/playwright.config.ts" states-send2-kept.spec.ts \
    --grep 'newer text in a reply waiting to be saved' \
    --repeat-each "$repeats" --retries 0
}
run before before-rates 96
run after after-rates 96
```

## Fix

- Reconcile a changed server ID in an edited reply when the new ID belongs to
  the same draft session, thread, and inbox. Keep the already saved reply,
  remove remote-only files from the deleted draft, and show the notice.
- Carry the server ID from the initial committed read into the replacement
  check. A saved working copy can supply its previously confirmed ID too.
  These IDs establish the old row within the mounted epoch. Send and
  schedule use the live session's confirmation.
- Give files whose bytes are still on this device fresh upload identities.
  Upload them to the replacement before treating them as available to send.
- Hold the draft read behind the save in the browser regression. Open the
  saved reply in a fresh browser context to exercise a remote-only file.
  Check the notices, file chip, and exactly one saved reply with the new
  text. The original composer case checks re-upload when it has the file
  bytes. Both cases reopen the thread to check what survived.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts`
- `apps/web/src/features/email-compose/tests/reply.ts`
- `apps/web/src/features/email-compose/views/reply-input.test.tsx`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/states-send2-kept.spec.ts`

## Prior art

_not recorded_
