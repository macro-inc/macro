---
pr: 13324
title: "fix(templates): keep pickers responsive and polish editor controls"
date: 2026-12-03
area: "templates"
crates:
  - "web"
paths:
  - "apps/web/src/features/project-templates/AGENTS.md"
  - "apps/web/src/features/project-templates/queries/templates.ts"
  - "apps/web/src/features/project-templates/views/project-template-controls.tsx"
  - "apps/web/src/features/projects/primitives/create-project.test.ts"
  - "apps/web/src/features/projects/views/create-project.tsx"
  - "apps/web/src/features/task-composer/views/mobile/task-composer.tsx"
  - "apps/web/src/features/task-composer/views/task-template-editor-dialog.tsx"
  - "apps/web/src/features/task-templates/AGENTS.md"
  - "apps/web/src/features/task-templates/views/mobile/task-template-controls.tsx"
  - "apps/web/src/features/task-templates/views/shared/task-template-controls.tsx"
  - "apps/web/src/features/task-templates/views/task-template-controls.tsx"
  - "apps/web/src/features/templates/AGENTS.md"
  - "apps/web/src/features/templates/components/template-date-pill.tsx"
  - "apps/web/src/features/templates/components/template-name-strip.tsx"
  - "apps/web/src/features/templates/components/template-picker.tsx"
  - "apps/web/src/features/templates/views/template-date-editor.tsx"
  - "apps/web/src/lib/i18n/locales/en/create.ts"
  - "docs/agent-guide/tasks.md"
  - "docs/guides/project-templates.md"
  - "docs/guides/task-templates.md"
severity: user-facing
source: enriched
---

# fix(templates): keep pickers responsive and polish editor controls

[#13324](https://github.com/macro-inc/macro/pull/13324), merged 2026-12-03.

## Symptom

Opening a project or task template picker could suspend the surrounding composer while loading template pages.

## Root cause

The query projection read pending page data, and the menu had no local boundary to own that loading state.

## Fix

`project-templates/queries/templates.ts` gates projection until data is ready, and picker content uses local Suspense. Template editor controls also consolidate sharing choices and update empty-date affordances.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/projects/primitives/create-project.test.ts` changes project creation coverage, and `apps/web/src/features/project-templates/AGENTS.md` records the local loading invariant.

## Prior art

None found.
