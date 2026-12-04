---
pr: 11418
title: "fix(email): settle a deleted draft in an open composer"
date: 2026-11-19
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/queries/draft-lifecycle-source.test.tsx"
  - "apps/web/src/features/email-compose/queries/draft-lifecycle.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ledger/waivers.tsv"
  - "apps/web/tests/email-e2e/states-compose-elsewhere.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): settle a deleted draft in an open composer

[#11418](https://github.com/macro-inc/macro/pull/11418), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

A discarded draft can stay editable in another browser that already has it
open. The composer ignores the failed lifecycle read and keeps Send active.

The two-browser regression failed at the missing notice in 90/96 attempts on `616f3d087b139f342f06111681aaadc4688b93ed` and passed in 96/96 attempts on `a0c558e5866e7d4d32effd6d0f5bf5bff404f534`.

| Bundle | Passed | Unavailable notice missing | Chromium crash or close | Stack setup failure |
| --- | ---: | ---: | ---: | ---: |
| Baseline | 0/96 | 90/96 | 5/96 | 1/96 |
| Candidate | 96/96 | 0/96 | 0/96 | 0/96 |

The stack setup timeout occurred while waiting for a free template database.

Both batches used services at `616f3d087b139f342f06111681aaadc4688b93ed`, two workers, no retries, and no capture.

```bash
FLEET=~/.cache/email-fix-medium
SCRATCH=$FLEET/efm-list
for phase in before after; do
  dist=$FLEET/main/dist
  if [ "$phase" = after ]; then dist=$SCRATCH/deleted-draft-open-dist; fi
  run=deleted-draft-open-$phase-rates
  "$FLEET/tools/e2e" 2 "$SCRATCH/$run.log" \
    EMAIL_E2E_STACK_POOL=0 EMAIL_E2E_DIST="$dist" EFM_RECORD_VIDEO= \
    EMAIL_E2E_COVERAGE_DIR="$SCRATCH/$run-ledger" EFM_ARTIFACTS="$SCRATCH/$run" \
    -- --config "$SCRATCH/playwright.config.ts" states-compose-elsewhere.spec.ts \
    --grep 'a draft deleted in one browser says so in the other' \
    --repeat-each 96 --retries 0
done
```

## Fix

- On the cookie transport, refresh the browser session and reread the
  draft after a refusal. A second refusal reports an unavailable draft
  to the existing composer lifecycle. A failed refresh remains retryable.
- Preserve retryable bearer-auth refusals. Cover a refused bearer read
  with a valid cookie session and the existing bearer 404 behavior.
- Enable the two-browser regression for the notice, disabled editor, and
  disabled Send explanation. Record the behavior in the compose guide.

With a browser cookie session, an already open draft in a shared thread
reaches the same unavailable state if the reader loses access. With no
newer edits to keep, the notice says
“This draft is no longer available.”

Created with Codex.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/queries/draft-lifecycle-source.test.tsx`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/ledger/waivers.tsv`
- `apps/web/tests/email-e2e/states-compose-elsewhere.spec.ts`

## Prior art

_not recorded_
