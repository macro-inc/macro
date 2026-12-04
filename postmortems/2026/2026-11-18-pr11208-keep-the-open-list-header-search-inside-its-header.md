---
pr: 11208
title: "fix(search): keep the open list header search inside its header"
date: 2026-11-18
area: "search"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/view-shell/ListHeader.tsx"
  - "apps/web/src/components/view-shell/browser-test/list-search.browser.e2e.ts"
  - "apps/web/src/components/view-shell/browser-test/list-search.tsx"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: enriched
---

# fix(search): keep the open list header search inside its header

[#11208](https://github.com/macro-inc/macro/pull/11208), merged 2026-11-18.

## Symptom

An open desktop list-header search could clip its close button or scroll other actions out of view.

## Root cause

The non-wide field in `ListHeaderSearch` used `shrink-0` at a fixed 224 px width.

## Fix

Remove that constraint in `apps/web/src/components/view-shell/ListHeader.tsx`. Let the field narrow to its existing 96 px minimum.

## How it was found

Measurements on development list headers showed clipping at a range of constrained widths.

## Prevention

Cover the shrinking search in `apps/web/src/components/view-shell/browser-test/list-search.browser.e2e.ts`.

## Prior art

None found.
