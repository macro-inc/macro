---
pr: 13333
title: "fix(templates): restore team ownership and guard pending selections"
date: 2026-12-03
area: "templates"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/util/taskComposerStorage.test.ts"
  - "apps/web/src/features/project-templates/AGENTS.md"
  - "apps/web/src/features/projects/views/create-project.test.tsx"
  - "apps/web/src/features/projects/views/create-project.tsx"
  - "apps/web/src/features/task-composer/views/task-template-editor-dialog.tsx"
  - "apps/web/src/features/task-templates/AGENTS.md"
  - "apps/web/src/features/templates/AGENTS.md"
  - "apps/web/src/features/templates/components/template-ownership-toggle.tsx"
  - "apps/web/src/features/templates/components/template-picker.tsx"
  - "docs/agent-guide/tasks.md"
  - "docs/guides/project-templates.md"
  - "docs/guides/task-templates.md"
severity: user-facing
source: backfilled
---

# fix(templates): restore team ownership and guard pending selections

[#13333](https://github.com/macro-inc/macro/pull/13333), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

New task and project templates lost their team-ownership control when the redundant header control was removed. Cached template choices could also close the picker without applying while property definitions were loading.

## Fix

- Use one shared footer ownership switch in both template editors. New templates can be personal or team-owned; existing ownership remains immutable.
- Preserve the independent sharing defaults for created tasks and projects, without restoring a header control.
- Disable loaded template choices and field actions until their property definitions are ready, while keeping the picker trigger usable on desktop and phone.
- Correct the template guides and app walkthrough for footer ownership, bare icons, and the Immediately date label.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/util/taskComposerStorage.test.ts`
- `apps/web/src/features/projects/views/create-project.test.tsx`

## Prior art

_not recorded_
