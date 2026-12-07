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
source: enriched
---

# fix(routines): show a knob with no value as one to set

[#11170](https://github.com/macro-inc/macro/pull/11170), merged 2026-11-18.

## Symptom

An empty text knob in a routine step looked like a tiny blank underline and was difficult to open.

## Root cause

The knob control rendered the text value directly even when it was blank.

## Fix

Detect blank text through `knobIsEmpty` in `routines/core/knobs.ts`. In `routine-step-knobs.tsx`, show the label and a plus in the sentence or Not set in settings, with an accessible name on the existing editor trigger.

## How it was found

_not recorded_

## Prevention

`routines/components/routine-step-knobs.test.tsx` covers the empty sentence and settings controls.

## Prior art

None found.
