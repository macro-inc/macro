---
pr: 11247
title: "fix(reviews): make room in the list header instead of hiding Search"
date: 2026-11-18
area: "reviews"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/view-shell/ListHeader.tsx"
  - "apps/web/src/features/reviews-view/browser-test/header.browser.e2e.ts"
  - "apps/web/src/features/reviews-view/browser-test/header.html"
  - "apps/web/src/features/reviews-view/browser-test/header.tsx"
  - "apps/web/src/features/reviews-view/browser-test/playwright.config.ts"
  - "apps/web/src/features/reviews-view/browser-test/vite.config.ts"
  - "apps/web/src/features/reviews-view/components/ReviewsStatusTabs.tsx"
  - "apps/web/src/features/reviews-view/reviews-view.tsx"
  - "apps/web/src/features/reviews-view/views/ReviewsListHeader.tsx"
  - "apps/web/src/lib/core/signal/create-label-collapse.ts"
  - "docs/agent-guide/tasks.md"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: enriched
---

# fix(reviews): make room in the list header instead of hiding Search

[#11247](https://github.com/macro-inc/macro/pull/11247), merged 2026-11-18.

## Symptom

The Search button in the desktop Reviews header could be clipped at narrow widths.

## Root cause

The Reviews header gave the scope and status labels their full widths before allocating space to the action row.

## Fix

`ReviewsListHeader` uses `createLabelCollapse` to switch status tabs to icons first and hide the scope label only if needed. It recomputes on resize so labels return when they fit.

## How it was found

Development browser measurements showed overflow with the sidebar docked and at narrower widths with it collapsed.

## Prevention

`apps/web/src/features/reviews-view/browser-test/header.browser.e2e.ts` covers responsive header controls.

## Prior art

- [#11208](https://github.com/macro-inc/macro/pull/11208): Fixed search layout inside an open list header.
