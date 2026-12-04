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
source: backfilled
---

# fix(properties): retain removed assignees across reopenings

[#10703](https://github.com/macro-inc/macro/pull/10703), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

Removing and saving a non-team assignee made their search return “No users found” after the picker was closed and reopened, so they could not be re-added.

## Fix

- Retain previously assigned user IDs in the record-level properties provider across assignment remounts and picker reopenings.
- Reset retention when the record changes, and keep unrelated contacts and users selected only in custom people fields excluded.
- Preserve selected-first ordering and add close/reopen, remount, and scope-isolation regression coverage.
- Update the assignee guidance to describe the lifecycle.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/editor/entity-property-editor.test.tsx`
- `apps/web/src/features/property/editors/popover/EntityEditor.test.tsx`

## Prior art

_not recorded_
