---
pr: 10354
title: "fix(properties): restore arrow navigation in assignee menus"
date: 2026-11-11
area: "properties"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/editors/popover/EditorPopover.tsx"
  - "apps/web/src/features/property/editors/popover/EntityEditor.test.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.tsx"
  - "apps/web/tests/functional/whatsapp-linked.spec.ts"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(properties): restore arrow navigation in assignee menus

[#10354](https://github.com/macro-inc/macro/pull/10354), merged 2026-11-11.

## Symptom

Arrow keys stopped moving the highlighted option in the Assignees property picker.

## Root cause

The document-level picker listener checked `defaultPrevented` after the enclosing Kobalte menu had consumed the navigation event.

## Fix

`PropertyEntitySelector.tsx` handles navigation on the search input before the parent menu sees it. `EditorPopover.tsx` keeps composing Escape events with the input method, including WebKit's composition key code.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/property/editors/popover/EntityEditor.test.tsx` extends keyboard coverage for the shared picker.

## Prior art

- [#9994](https://github.com/macro-inc/macro/pull/9994): Added the default-prevented guard involved in the event-order regression.
