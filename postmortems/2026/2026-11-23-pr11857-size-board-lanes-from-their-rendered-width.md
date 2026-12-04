---
pr: 11857
title: "fix(kanban): size board lanes from their rendered width"
date: 2026-11-23
area: "kanban"
crates:
  - "web"
paths:
  - "apps/web/src/components/kanban/kanban-board.tsx"
  - "apps/web/src/components/kanban/kanban-virtualizer.ts"
  - "apps/web/src/features/crm/browser-test/board.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/board.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(kanban): size board lanes from their rendered width

[#11857](https://github.com/macro-inc/macro/pull/11857), merged 2026-11-23.

## Symptom

Board lanes overlapped and the last lane could extend past the scroll range when the root text size increased.

## Root cause

The virtualizer in `kanban-virtualizer.ts` allocated fixed 336-pixel slots while lane widths were set in rems.

## Fix

The board observes actual mounted lane widths and uses the measured width as the virtualizer estimate for all lanes. It preserves the viewport anchor or end position when sizes change.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/browser-test/board.browser.e2e.ts` adds lane sizing coverage.

## Prior art

None found.
