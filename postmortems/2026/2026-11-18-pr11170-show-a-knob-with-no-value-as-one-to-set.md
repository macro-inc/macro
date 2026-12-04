---
pr: 11170
title: "fix(routines): show a knob with no value as one to set"
date: 2026-11-18
area: "routines"
crates:
  - "web"
paths:
  - "apps/web/src/features/routines/components/routine-step-knobs.test.tsx"
  - "apps/web/src/features/routines/components/routine-step-knobs.tsx"
  - "apps/web/src/features/routines/core/knobs.ts"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(routines): show a knob with no value as one to set

[#11170](https://github.com/macro-inc/macro/pull/11170), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

A code step's text knob with an empty value rendered as an empty underlined span in the step's sentence: nearly invisible, and only a sliver of it opened the editor.

## Fix

- An empty text knob shows a + and the knob's label in the sentence, with a dashed underline (the dashed "fills in" look template references use). Under **Settings**, where the label already sits beside it, it reads **Not set**. Its accessible name is `<label>: not set. Set it`, and it opens the same editor.
- `knobIsEmpty` in `core/knobs.ts`: only a text knob can be empty; `routine_program` requires every other kind's value (a choice is one of its options, a number is finite, a question is non-blank).
- Suggestion cards get it too, since they render the same sentence.
- The agent guide's knob paragraph says how an empty knob looks.

The knob surface isn't translated yet, so the new strings stay literal to match it (i18n rule: match the surface).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/routines/components/routine-step-knobs.test.tsx`

## Prior art

_not recorded_
