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
source: enriched
---

# fix(routines): let people select and copy routine code, output and errors

[#11415](https://github.com/macro-inc/macro/pull/11415), merged 2026-11-20.

## Symptom

Routine source code, output, and errors could not be selected or copied.

## Root cause

Routine displays inherited the app-wide selection restriction without opting their text back in.

## Fix

Apply `select-text` to routine messages and `select-children` to code blocks. Update the step, review, and run displays where users read those values.

## How it was found

Users reported being unable to select routine step code.

## Prevention

No new regression test added.

## Prior art

None found.
