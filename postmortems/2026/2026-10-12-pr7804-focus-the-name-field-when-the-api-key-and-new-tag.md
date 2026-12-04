---
pr: 7804
title: "fix(settings): focus the name field when the API key and new tag dialogs open"
date: 2026-10-12
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/tags/TagEditorDialog.test.tsx"
  - "apps/web/src/features/property/tags/TagEditorDialog.tsx"
  - "apps/web/src/features/settings/ApiKeys.test.tsx"
  - "apps/web/src/features/settings/ApiKeys.tsx"
severity: user-facing
source: enriched
---

# fix(settings): focus the name field when the API key and new tag dialogs open

[#7804](https://github.com/macro-inc/macro/pull/7804), merged 2026-10-12.

## Symptom

The Create key and New tag dialogs focused Close instead of the Name input, so typing could trigger shortcuts.

## Root cause

Kobalte's first-tabbable-element autofocus overrode the input's autofocus and the delayed focus in the tag editor.

## Fix

`ApiKeys.tsx` and `TagEditorDialog.tsx` override `onOpenAutoFocus` and move focus to Name when creating. The tag edit dialog keeps its default focus behavior.

## How it was found

The added tests reproduced focus landing on Close.

## Prevention

`ApiKeys.test.tsx` and `TagEditorDialog.test.tsx` assert initial Name focus.

## Prior art

- [#7792](https://github.com/macro-inc/macro/pull/7792): Referenced in the fix for these dialogs' autofocus.
