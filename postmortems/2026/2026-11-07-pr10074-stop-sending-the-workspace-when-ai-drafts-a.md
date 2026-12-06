---
pr: 10074
title: "fix(routines): stop sending the workspace when AI drafts a routine"
date: 2026-11-07
area: "routines"
crates:
  - "web"
paths:
  - "apps/web/src/features/routines/queries/compose-routine.test.ts"
  - "apps/web/src/features/routines/queries/compose-routine.ts"
  - "apps/web/src/features/routines/queries/compose-step.test.ts"
  - "apps/web/src/features/routines/queries/step-sources.test.ts"
  - "apps/web/src/features/routines/queries/step-sources.ts"
  - "apps/web/src/features/routines/routine-ai-composer.test.tsx"
  - "apps/web/src/features/routines/routine-ai-composer.tsx"
  - "apps/web/src/features/routines/routine-step-author.tsx"
severity: user-facing
source: enriched
---

# fix(routines): stop sending the workspace when AI drafts a routine

[#10074](https://github.com/macro-inc/macro/pull/10074), merged 2026-11-07.

## Symptom

Drafting a routine or step could fail with HTTP 413 in a large workspace.

## Root cause

`DraftContext.workspace` serialized the full workspace into a request with a 2 MB limit.

## Fix

`compose-routine.ts` omits workspace from `requestDraft` and reports a specific oversized-draft error for 413. The composers stop gathering the unused workspace data and remove `step-sources.ts`.

## How it was found

_not recorded_

## Prevention

`compose-routine.test.ts` and `compose-step.test.ts` check the draft request shape.

## Prior art

None found.
