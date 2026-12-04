---
pr: 8920
title: "fix(saved-views): clarify the sidebar empty state"
date: 2026-10-27
area: "saved-views"
crates:
  - "web"
paths:
  - "apps/web/src/features/saved-views/AGENTS.md"
  - "apps/web/src/features/saved-views/components/saved-view-list.tsx"
  - "apps/web/src/features/saved-views/components/saved-view-picker.tsx"
  - "apps/web/src/features/tasks-view/AGENTS.md"
  - "apps/web/src/features/tasks-view/views/task-saved-views.tsx"
  - "apps/web/src/lib/i18n/locales/en/view-menus.ts"
  - "docs/agent-guide/tasks.md"
  - "docs/design/saved-views.md"
severity: user-facing
source: backfilled
---

# fix(saved-views): clarify the sidebar empty state

[#8920](https://github.com/macro-inc/macro/pull/8920), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

The saved-view empty state needs a concise explanation and a clear
starting action rather than a long description of saved settings.

## Fix

- Show “Your go-to views” and “Save your setup for next time.” above a
  neutral icon-only **+** button with a **Create view** tooltip in the sidebar and
  mobile picker, grouped by a subtle rounded border with 12px padding and
  no shadow.
- Hide the sidebar header’s duplicate plus while the empty-state CTA is
  visible, keeping it when collapsed or populated.
- Start the existing unsaved draft flow, closing the mobile picker first.
- Keep keyboard activation separate from task-list selection shortcuts.
- Update the Tasks guidance and saved-view design documentation.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
