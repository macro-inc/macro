---
pr: 10792
title: "fix(projects): keep the Tasks header on screen at phone width"
date: 2026-11-14
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/projects/browser-test/tasks-header/fixture.tsx"
  - "apps/web/src/features/projects/browser-test/tasks-header/index.html"
  - "apps/web/src/features/projects/browser-test/tasks-header/playwright.config.ts"
  - "apps/web/src/features/projects/browser-test/tasks-header/stubs.tsx"
  - "apps/web/src/features/projects/browser-test/tasks-header/tasks-header.browser.e2e.ts"
  - "apps/web/src/features/projects/browser-test/tasks-header/vite.config.ts"
  - "apps/web/src/features/projects/components/project-skeletons.tsx"
  - "apps/web/src/features/projects/components/project-task-search.tsx"
  - "apps/web/src/features/projects/views/add-project-tasks.tsx"
  - "apps/web/src/features/projects/views/project-tasks-list.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(projects): keep the Tasks header on screen at phone width

[#10792](https://github.com/macro-inc/macro/pull/10792), merged 2026-11-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On a phone the project Tasks header ran past the right edge: at 390px New task was cut off, and with search open Add existing tasks and New task were off screen up to 430px. On phones (touch, under 640px) both actions now collapse to icon buttons named with `aria-label`, the open search field narrows when the row runs out of room, and the loading skeleton draws the two actions as circles; tablets and desktop are unchanged, and a new Playwright fixture renders the real row at 320–430px phone widths, a tablet and desktop. Moving New task into the floating create pill, as CRM record tabs do, would need a desktop/mobile view split under the device-composition rule, which the larger rework of this header in #10534 already does, so this keeps both actions in place until that lands.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/projects/browser-test/tasks-header/fixture.tsx`
- `apps/web/src/features/projects/browser-test/tasks-header/index.html`
- `apps/web/src/features/projects/browser-test/tasks-header/playwright.config.ts`
- `apps/web/src/features/projects/browser-test/tasks-header/stubs.tsx`
- `apps/web/src/features/projects/browser-test/tasks-header/tasks-header.browser.e2e.ts`
- `apps/web/src/features/projects/browser-test/tasks-header/vite.config.ts`

## Prior art

_not recorded_
