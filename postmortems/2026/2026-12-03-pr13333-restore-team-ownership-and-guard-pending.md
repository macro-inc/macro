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
source: enriched
---

# fix(templates): restore team ownership and guard pending selections

[#13333](https://github.com/macro-inc/macro/pull/13333), merged 2026-12-03.

## Symptom

New task and project templates lost team ownership selection. Choosing a cached template could close its picker before the template applied.

## Root cause

Removing the header control left no ownership input. Loaded template choices stayed actionable before their property definitions were ready.

## Fix

Add a shared footer ownership toggle for new templates and keep existing ownership fixed. Disable pending template choices and field actions until definitions load, while preserving the picker trigger.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/features/projects/views/create-project.test.tsx` and template composer tests for ownership and loading behavior.

## Prior art

- [#13324](https://github.com/macro-inc/macro/pull/13324): It removed the earlier header control while updating template editor behavior.
