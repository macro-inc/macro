---
pr: 10463
title: "fix(properties): keep removed assignees searchable"
date: 2026-11-12
area: "properties"
crates:
  - "sdk-mcp"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/unified-filter-dropdown.test.ts"
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/editor/entity-property-editor.test.tsx"
  - "apps/web/src/features/property/editor/entity-property-editor.tsx"
  - "apps/web/src/features/property/editors/popover/EntityEditor.test.tsx"
  - "apps/web/src/features/property/editors/popover/EntityEditor.tsx"
  - "apps/web/src/features/property/editors/selectors/scoped-user-options.ts"
  - "apps/web/src/features/soup/assignee-picker.tsx"
  - "docs/agent-guide/tasks.md"
  - "packages/sdk-mcp/src/__snapshots__/tools.entity.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.method.json"
severity: user-facing
source: backfilled
---

# fix(properties): keep removed assignees searchable

[#10463](https://github.com/macro-inc/macro/pull/10463), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Assignees outside the current team roster were retained only while selected. Removing one during an edit made their search return “No users found” and prevented re-adding them.

## Fix

- Keep initially selected users available for removal and re-adding throughout the same editing session in property editors and assignee filters.
- Preserve the existing team-only roster for new selections and the behavior after closing without the removed user.
- Update the assignee guidance and regression coverage.
- Refresh the MCP schema snapshots for client-minted row IDs.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/filters-bar/unified-filter-dropdown.test.ts`
- `apps/web/src/features/property/editor/entity-property-editor.test.tsx`
- `apps/web/src/features/property/editors/popover/EntityEditor.test.tsx`

## Prior art

_not recorded_
