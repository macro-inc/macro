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
source: backfilled
---

# fix(routines): stop sending the workspace when AI drafts a routine

[#10074](https://github.com/macro-inc/macro/pull/10074), merged 2026-11-07.

## Symptom

_not recorded_

## Root cause

Drafting a routine or a step with AI sent the user's whole workspace (labels, tags, channels, folders, people, agents) in `DraftContext.workspace`. In large workspaces that body exceeds the drafts endpoint's 2 MB limit, so `POST /scheduled-actions/drafts` returns 413 and drafting fails.

## Fix

- `draftContext` no longer sends `workspace`; the server already defaults it (`#[serde(default)]`), so no backend or API change. This covers the routine composer and the step author, which share `requestDraft`.
- `useComposerContext` stops gathering labels, tags, channels, quick-access folders and people, and the agent roster; `queries/step-sources.ts`, only used for this, is removed.
- A 413 from the drafts endpoint shows "This routine is too large for AI to draft" instead of the generic failure.
- Tests assert the routine and step draft requests carry no `workspace`, and cover the 413 message.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/routines/queries/compose-routine.test.ts`
- `apps/web/src/features/routines/queries/compose-step.test.ts`
- `apps/web/src/features/routines/queries/step-sources.test.ts`
- `apps/web/src/features/routines/routine-ai-composer.test.tsx`

## Prior art

_not recorded_
