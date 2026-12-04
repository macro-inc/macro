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
source: backfilled
---

# fix(templates): keep pickers responsive and polish editor controls

[#13324](https://github.com/macro-inc/macro/pull/13324), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Opening a template picker could suspend its surrounding composer while template pages loaded. Template editors also duplicated sharing controls and used inconsistent empty-date affordances.

## Fix

Pending page reads are guarded before projection, and desktop and phone picker content has a local Suspense boundary. The trigger remains available while loading; the menu owns its loading state and disables actions that require definitions.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/projects/primitives/create-project.test.ts`

## Prior art

_not recorded_
