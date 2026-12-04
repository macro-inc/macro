---
pr: 12340
title: "fix(assignees): let accounts without a team assign themselves"
date: 2026-11-29
area: "assignees"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/editor/entity-property-editor.test.tsx"
  - "apps/web/src/features/property/editor/entity-property-editor.tsx"
  - "apps/web/src/features/property/editor/saved-value-guard.test.tsx"
  - "apps/web/src/features/property/editors/popover/EntityEditor.test.tsx"
  - "apps/web/src/features/property/editors/popover/EntityEditor.tsx"
  - "apps/web/src/features/property/editors/selectors/scoped-user-options.ts"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(assignees): let accounts without a team assign themselves

[#12340](https://github.com/macro-inc/macro/pull/12340), merged 2026-11-29.

## Symptom

Users without a team could not assign themselves to tasks or projects through the assignee picker.

## Root cause

`scopedUserOptions` built options from the team roster and agents. A no-team response produced an empty roster, omitting the signed-in viewer.

## Fix

Add the viewer to the shared assignee options and deduplicate against the roster. Both property editors can now select the viewer without a team.

## How it was found

_not recorded_

## Prevention

Updated `property/editor/entity-property-editor.test.tsx` and `property/editors/popover/EntityEditor.test.tsx`.

## Prior art

None found.
