---
pr: 12496
title: "fix(agents): let a question's Other answer be typed as soon as it is chosen"
date: 2026-11-30
area: "agents"
crates:
  - "agent_fold"
  - "folds"
  - "web"
paths:
  - "apps/web/src/features/agent-interactions/components/ElicitationForm.test.tsx"
  - "apps/web/src/features/agent-interactions/components/ElicitationForm.tsx"
  - "apps/web/src/features/agent-interactions/components/InteractionCard.test.tsx"
  - "crates/folds/agent_fold/src/domain/test/elicitation.rs"
severity: user-facing
source: backfilled
---

# fix(agents): let a question's Other answer be typed as soon as it is chosen

[#12496](https://github.com/macro-inc/macro/pull/12496), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

When an agent asked a multi-choice question with an "Other" option, choosing Other left the cursor on its checkbox. Typing went nowhere, and Submit stayed disabled because Other was still empty. Clicking into the Other text box didn't choose Other either.

## Fix

- Choosing Other by its box puts the cursor in the Other text box, for single-choice and multi-choice questions.
- Clicking into the text box selects Other on a single-choice question. On a multi-choice question, the ticked options stay until something is typed, because a typed Other answer replaces them.
- Typing still selects Other, and arrow keys in a radio group work as before.
- The backend needed no change: Claude's `question_N_custom` field is already folded into the question's `customField`. A new fold test pins that a multi-choice question's typed answer wins over its ticked options.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agent-interactions/components/ElicitationForm.test.tsx`
- `apps/web/src/features/agent-interactions/components/InteractionCard.test.tsx`

## Prior art

_not recorded_
