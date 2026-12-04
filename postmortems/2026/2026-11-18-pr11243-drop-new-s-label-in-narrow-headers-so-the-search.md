---
pr: 11243
title: "fix(search): drop New's label in narrow headers so the search fits"
date: 2026-11-18
area: "search"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/view-shell/ViewCreateButton.tsx"
  - "apps/web/src/components/view-shell/browser-test/list-search.browser.e2e.ts"
  - "apps/web/src/components/view-shell/browser-test/list-search.tsx"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: enriched
---

# fix(search): drop New's label in narrow headers so the search fits

[#11243](https://github.com/macro-inc/macro/pull/11243), merged 2026-11-18.

## Symptom

The search field and its close button were clipped in narrow Companies and Sales Tasks headers.

## Root cause

The open search could shrink only to its minimum width, while `ViewCreateButton` still used header space for its text label.

## Fix

Hide the New label when a toolbar header container is 600 pixels or narrower. Keep the icon, accessible name, tooltip, and menu caret where applicable.

## How it was found

Browser measurements recorded clipping in the Companies and Sales Tasks headers.

## Prevention

`view-shell/browser-test/list-search.browser.e2e.ts` checks narrow header search and New button sizing.

## Prior art

- [#11208](https://github.com/macro-inc/macro/pull/11208): Made open list search shrink to fit inside the header.
