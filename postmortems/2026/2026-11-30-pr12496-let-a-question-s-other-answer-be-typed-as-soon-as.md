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
source: enriched
---

# fix(agents): let a question's Other answer be typed as soon as it is chosen

[#12496](https://github.com/macro-inc/macro/pull/12496), merged 2026-11-30.

## Symptom

Selecting Other in an agent question could leave focus on the choice control, so typing did not fill the answer and Submit stayed disabled.

## Root cause

`ElicitationForm` did not transfer focus to the custom field when Other was chosen, and focusing that field did not select Other for single-choice questions.

## Fix

`ElicitationForm.tsx` focuses the custom field on selection. A single-choice field activates Other on focus, while a multi-choice field replaces ticked options when text is entered.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/agent-interactions/components/ElicitationForm.test.tsx` and `InteractionCard.test.tsx` cover focus and submission. `crates/folds/agent_fold/src/domain/test/elicitation.rs` verifies that the typed answer takes precedence.

## Prior art

None found.
