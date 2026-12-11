---
pr: 880
title: "fix(templates): restore template picking, changed state, and search focus"
date: 2026-12-11
area: "templates"
crates:
  - "web"
paths:
  - "apps/web/src/components/date-selector/AGENTS.md"
  - "apps/web/src/components/date-selector/date-selector.tsx"
  - "apps/web/src/features/block-md/util/taskComposerStorage.test.ts"
  - "apps/web/src/features/project-templates/queries/templates.ts"
  - "apps/web/src/features/projects/primitives/create-project.test.ts"
  - "apps/web/src/features/projects/views/create-project.test.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyDateSelector.tsx"
  - "apps/web/src/features/task-composer/primitives/task-composer.ts"
  - "apps/web/src/features/templates/components/template-picker.tsx"
  - "apps/web/src/features/templates/queries/configuration.ts"
  - "apps/web/src/features/templates/views/shared/template-date-editor-body.tsx"
  - "apps/web/src/features/templates/views/template-date-editor.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: written
---

# fix(templates): restore template picking, changed state, and search focus

[#880](https://github.com/macro-inc/macro-internal/pull/880).

## Symptom

Choosing, editing, or reapplying a saved task template did nothing when it had date rules, which every new template has. Applying a project template failed when a starter task was unassigned or assigned to the lead. Changing one property on an applied template did not show the changed dot, Reset, or Update template. Typing in the template date popovers and in the task and project template pickers did nothing until the search was clicked.

## Root cause

`templateContents` copied `configuration.dates`, and the project template query copied non-person starter assignees, straight from query data, which is a Solid store proxy; drafts `structuredClone` template contents and threw `DataCloneError`. `areTemplateFieldsDirty` compared `currentTemplateState()`, which reads `unwrap(propertyValues)` and so never subscribed to nested property edits. The date editor and the picker focused their search on connect or in a microtask, and the dropdown menu took focus as it mounted, after them.

## Fix

Unwrap `dates` in `templateContents` and copy every starter assignee kind in `projectTemplateContents`. Track `propertyValues` deeply in `areTemplateFieldsDirty` while a saved template is applied. Focus the desktop menu searches with `useSearchInputFocus`, which waits for the menu to settle, and drop `DateSelector`'s focus on connect; phone sheets keep their own focus.

## How it was found

A report that template interactions were broken. It was reproduced in a headless browser on a local stack: the page errors and missing changed state showed directly, and the focus loss showed in `document.activeElement` after opening each menu.

## Prevention

`taskComposerStorage.test.ts` now applies a template with date rules from the reactive query cache and checks the changed state after a single field edit, and `create-project.test.ts` clones starter tasks built from store data; all three fail without the fix. The focus race needs real browser focus, so the agent guide's task template steps now check search focus and single-field changes.

## Prior art

- [#2841](https://github.com/macro-inc/macro/pull/2841) `postmortems/2026/2026-04-24-pr2841-keep-filter-search-input-focused-when-submenu-is.md`: the menu library's deferred autofocus steals focus from an input focused earlier; focus has to follow it.
- [#13127](https://github.com/macro-inc/macro/pull/13127) `postmortems/2026/2026-12-02-pr13127-open-the-rename-dialog-on-its-name-field.md`: a dialog's default autofocus raced the intended input.
