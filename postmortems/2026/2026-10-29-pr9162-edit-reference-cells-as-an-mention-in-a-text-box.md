---
pr: 9162
title: "fix(database): edit reference cells as an @ mention in a text box"
date: 2026-10-29
area: "database"
crates:
  - "web"
paths:
  - "apps/web/src/features/database/components/grid-cell.preview.test.tsx"
  - "apps/web/src/features/database/components/grid-cell.tsx"
severity: user-facing
source: backfilled
---

# fix(database): edit reference cells as an @ mention in a text box

[#9162](https://github.com/macro-inc/macro/pull/9162), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Clicking a Document (or other reference) cell opened the mention menu over an invisible, caret-less input layered on the existing label. Typing filtered the menu, but nothing showed you could type. Before #7774 the cell read like a text box with `@` typed into it.

## Fix

Clicking (or typing into) a reference cell turns it back into a text box seeded with a real `@`, with a visible caret and the old label hidden while picking. Typing after the `@` filters the same mention menu, scoped to the column's type. Escape restores the original label without writing; #7774's mounted-preview fix is kept.

**Click an empty Document cell**



**Type to filter**



🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/database/components/grid-cell.preview.test.tsx`

## Prior art

_not recorded_
