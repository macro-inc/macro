---
pr: 10703
title: "fix(properties): retain removed assignees across reopenings"
date: 2026-11-13
area: "properties"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/context/PropertiesContext.tsx"
  - "apps/web/src/features/property/editor/entity-property-editor.test.tsx"
  - "apps/web/src/features/property/editor/entity-property-editor.tsx"
  - "apps/web/src/features/property/editors/popover/EntityEditor.test.tsx"
  - "apps/web/src/features/property/editors/popover/EntityEditor.tsx"
  - "apps/web/src/features/property/editors/selectors/scoped-user-options.ts"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(properties): retain removed assignees across reopenings

[#10703](https://github.com/macro-inc/macro/pull/10703), merged 2026-11-13.

## Symptom

Removing and saving a non-team assignee could make that person unsearchable after reopening the picker.

## Root cause

The retention state was tied to the editor instance, which unmounted when the picker closed.

## Fix

`PropertiesContext.tsx` retains previously assigned user IDs for the record. `entity-property-editor.tsx` reads the retained IDs and keeps them scoped to the assignee field and current record.

## How it was found

_not recorded_

## Prevention

`entity-property-editor.test.tsx` and `EntityEditor.test.tsx` cover reopen, remount, and record isolation.

## Prior art

- [#10463](https://github.com/macro-inc/macro/pull/10463): Kept removed assignees searchable before the retention state moved to the record.
