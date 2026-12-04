---
pr: 7925
title: "fix(editor): refine floating toolbar and AI edit send button"
date: 2026-10-12
area: "editor"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Toolbar.tsx"
  - "apps/web/src/features/block-md/component/MarkdownPopup.tsx"
  - "docs/AGENT_GUIDE/channels.md"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: backfilled
---

# fix(editor): refine floating toolbar and AI edit send button

[#7925](https://github.com/macro-inc/macro/pull/7925), merged 2026-10-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Refine the shared floating toolbar with a 36px minimum control-row height, concentric button corners, and a white light-mode surface with a thin border and soft shadow. Keep the raised dark-mode treatment and match menu hover styling.

Use the shared Send button for selected-text AI edits: a black button with a white arrow when an instruction is entered in light mode, and a muted disabled state for empty or whitespace-only prompts. Update the app agent guides for both changes.

## How it was found

_not recorded_

## Prevention

- `just check`
- Button tests: 5 passed
- Inspected the reference toolbar in the browser and verified the updated toolbar geometry in the local Macro app.
- Browser component previews verified light/dark toolbar appearance, hover/dropdown behavior, and empty, whitespace-only, and enabled send-button states.
- No AI edit request was submitted during visual verification.

## Prior art

_not recorded_
