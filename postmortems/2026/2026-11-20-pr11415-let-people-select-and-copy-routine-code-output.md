---
pr: 11415
title: "fix(routines): let people select and copy routine code, output and errors"
date: 2026-11-20
area: "routines"
crates:
  - "web"
paths:
  - "apps/web/src/features/routines/browser-test/code-selection.browser.e2e.ts"
  - "apps/web/src/features/routines/browser-test/code.html"
  - "apps/web/src/features/routines/browser-test/code.tsx"
  - "apps/web/src/features/routines/browser-test/playwright.config.ts"
  - "apps/web/src/features/routines/browser-test/vite.config.ts"
  - "apps/web/src/features/routines/components/routine-code-review.tsx"
  - "apps/web/src/features/routines/components/routine-code-step.tsx"
  - "apps/web/src/features/routines/components/routine-run-detail.tsx"
  - "apps/web/src/features/routines/components/routine-step-change.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(routines): let people select and copy routine code, output and errors

[#11415](https://github.com/macro-inc/macro/pull/11415), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

The app turns text selection off for every element by default
(`apps/web/src/index.css`), and only inputs, paragraph text, markdown and a few
other surfaces turn it back on. A routine's code blocks didn't, so a person
can't drag across a code step's source to copy a line, or copy a run's output
or an error. People reported they couldn't select or copy a step's code.

## Fix

- Each routine block that shows code, output or an error opts its text back in
  to selection (`select-text`, plus `select-children` on code blocks):
  - a code step's source and its type-check problems (`routine-code-step.tsx`)
  - a rewritten step's code change and its problems (`routine-step-change.tsx`)
  - a paused routine's reason, which can hold the proposed update's
    type-check errors, and the proposed update itself (`routine-code-review.tsx`)
  - a run's step output, a failed step's error and a run's own error
    (`routine-run-detail.tsx`)
- A Playwright fixture (`features/routines/browser-test/`) renders those
  blocks with sample data, drags across each one as a person would, presses
  copy, and checks what reached the clipboard. Each test fails without this
  change: nothing gets selected.
- The app agent guide says these blocks are selectable.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/routines/browser-test/code-selection.browser.e2e.ts`
- `apps/web/src/features/routines/browser-test/code.html`
- `apps/web/src/features/routines/browser-test/code.tsx`
- `apps/web/src/features/routines/browser-test/playwright.config.ts`
- `apps/web/src/features/routines/browser-test/vite.config.ts`

## Prior art

_not recorded_
