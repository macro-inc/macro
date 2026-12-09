---
pr: 10489
title: "fix(routines): send a draft again when its connection drops"
date: 2026-11-12
area: "routines"
crates:
  - "scheduled_action"
  - "web"
paths:
  - "apps/web/src/features/routines/queries/compose-routine.test.ts"
  - "apps/web/src/features/routines/queries/compose-routine.ts"
  - "apps/web/src/features/routines/queries/compose-step.ts"
  - "apps/web/src/features/routines/routine-ai-composer.tsx"
  - "apps/web/src/features/routines/routine-step-author.tsx"
  - "crates/scheduled_action/AGENTS.md"
severity: user-facing
source: enriched
---

# fix(routines): send a draft again when its connection drops

[#10489](https://github.com/macro-inc/macro/pull/10489), merged 2026-11-12.

## Symptom

A routine draft could end with a generic drafting error after its connection dropped while the drafter was still working.

## Root cause

`requestDraft` treated an unanswered transport failure like a drafting failure. Cancelling the request also caused the server to clean up the draft.

## Fix

`compose-routine.ts` retries once after one second when no response arrived. If that fails again, it reports the connection problem.

## How it was found

A trace showed the browser request dropping after 33 seconds while the drafting session was still active.

## Prevention

`apps/web/src/features/routines/queries/compose-routine.test.ts` covers the retry and error handling.

## Prior art

None found.
