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
source: enriched
---

# fix(projects): keep the Tasks header on screen at phone width

[#10792](https://github.com/macro-inc/macro/pull/10792), merged 2026-11-14.

## Symptom

At phone widths, the project Tasks header could cut off New task and push Add existing tasks out of view when search was open.

## Root cause

Both action buttons kept text labels, and `project-task-search.tsx` kept the open input from shrinking.

## Fix

The project Tasks actions switch to accessible icon buttons on phones, and the search field can shrink. `project-skeletons.tsx` matches the compact action sizes.

## How it was found

The PR records overflow at 390 pixels and with search open up to 430 pixels.

## Prevention

`apps/web/src/features/projects/browser-test/tasks-header/tasks-header.browser.e2e.ts` exercises the real header at phone, tablet, and desktop widths.

## Prior art

None found.
