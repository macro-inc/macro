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
source: backfilled
---

# fix(assignees): let accounts without a team assign themselves

[#12340](https://github.com/macro-inc/macro/pull/12340), merged 2026-11-29.

## Symptom

_not recorded_

## Root cause

Someone without a team couldn't assign themselves to anything. The Assignees picker offered only Macro and Cursor, so a project they created never appeared under **My projects** and a task left unassigned never reached **My tasks**.

`GET /team` answers 204 for an account with no team, so the Assignees roster is empty. The editors built their options from that roster plus agents and never added the viewer. The backend already accepts the assignment; only the options were missing.

## Fix

Both Assignees editors build their options in one shared function, `scopedUserOptions`. It now adds the signed-in viewer once, by id, at the front when the roster doesn't already hold them:

```
before: roster (empty without a team) + agents + retained
after:  viewer (if not in roster) + roster + agents + retained
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/editor/entity-property-editor.test.tsx`
- `apps/web/src/features/property/editor/saved-value-guard.test.tsx`
- `apps/web/src/features/property/editors/popover/EntityEditor.test.tsx`

## Prior art

_not recorded_
