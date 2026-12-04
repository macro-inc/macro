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
source: backfilled
---

# fix(properties): restore arrow navigation in assignee menus

[#10354](https://github.com/macro-inc/macro/pull/10354), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

Arrow keys stopped moving through Assignees in task property popovers. The
`defaultPrevented` guard added in b7ea492327 (#9994) runs in a document-level
listener, after Kobalte has consumed navigation keys for the enclosing menu.
The search field keeps focus, but the picker never updates its highlighted row.

## Fix

Run the existing navigation handler on the picker search input, before the
parent dropdown processes the event. Stop propagation only for handled keys.
Preserve IME confirmation and let composing Escape reach the input method
without dismissing the popover, including WebKit's key-code-229 events.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/editors/popover/EntityEditor.test.tsx`
- `apps/web/tests/functional/whatsapp-linked.spec.ts`

## Prior art

_not recorded_
