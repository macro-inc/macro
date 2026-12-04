---
pr: 12311
title: "fix(routines): keep picked items inside the step card"
date: 2026-11-27
area: "routines"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/routines/browser-test/knob-overflow.browser.e2e.ts"
  - "apps/web/src/features/routines/browser-test/knobs.html"
  - "apps/web/src/features/routines/browser-test/knobs.tsx"
  - "apps/web/src/features/routines/browser-test/stubs/entities.ts"
  - "apps/web/src/features/routines/browser-test/stubs/entity-display.tsx"
  - "apps/web/src/features/routines/browser-test/stubs/quick-access.ts"
  - "apps/web/src/features/routines/browser-test/stubs/user-icon.tsx"
  - "apps/web/src/features/routines/browser-test/vite.config.ts"
  - "apps/web/src/features/routines/components/routine-knob-entity.tsx"
  - "apps/web/src/features/routines/components/routine-step-knobs.tsx"
severity: user-facing
source: enriched
---

# fix(routines): keep picked items inside the step card

[#12311](https://github.com/macro-inc/macro/pull/12311), merged 2026-11-27.

## Symptom

Long names in a routine step could overflow the card and make a phone page scroll horizontally. A long settings value could also wrap its label.

## Root cause

`KnobEntityValue` used an inline flex row whose minimum size retained the unbroken item name. That grew the sentence's grid item past its card.

## Fix

`routine-knob-entity.tsx` uses an inline grid with a shrinkable name column and an ellipsis. The sentence reserves space for punctuation, and the settings row keeps its label from wrapping.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/routines/browser-test/knob-overflow.browser.e2e.ts` covers long names in routine steps.

## Prior art

None found.
