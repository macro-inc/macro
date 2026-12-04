---
pr: 2185
title: "fix(soup): hide disabled context menu items"
date: 2026-03-25
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-entity-actions-menu.tsx"
severity: user-facing
source: backfilled
---

# fix(soup): hide disabled context menu items

[#2185](https://github.com/macro-inc/macro/pull/2185), merged 2026-03-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Disabled context menu actions (right-click menu on soup entities) are now hidden instead of shown greyed out
- Each `MenuItem` is wrapped in a SolidJS `<Show>` conditional so only actionable options appear

## How it was found

_not recorded_

## Prevention

- [ ] Right-click an email entity in soup view — verify sender-specific actions (Block Sender, etc.) only appear for emails
- [ ] Right-click a document — verify Rename, Copy Branch Name, Share only appear when applicable
- [ ] Multi-select entities — verify menu shows only actions valid for the selection
- [ ] Verify no regressions in action execution

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Prior art

_not recorded_
