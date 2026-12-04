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
source: enriched
---

# fix(properties): keep removed assignees searchable

[#10463](https://github.com/macro-inc/macro/pull/10463), merged 2026-11-12.

## Symptom

Removing an assignee outside the team made their name unsearchable for the rest of the edit.

## Root cause

The property editors and filters included outside-roster users only while they were actively selected.

## Fix

Keep the initial selections available for the active editing session. Users can remove and re-add them during that session while new candidates still come from the team roster.

## How it was found

_not recorded_

## Prevention

Cover the reopened selection path in `entity-property-editor.test.tsx`, `EntityEditor.test.tsx`, and `unified-filter-dropdown.test.ts`.

## Prior art

None found.
