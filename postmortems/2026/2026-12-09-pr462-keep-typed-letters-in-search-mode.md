---
pr: 462
title: "fix(create-menu): keep typed letters in search mode"
date: 2026-12-09
area: "create-menu"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/components/app/GlobalHotkeys.tsx"
  - "apps/web/src/features/command/Launcher.chord.test.tsx"
  - "apps/web/src/features/command/Launcher.tsx"
  - "apps/web/src/features/command/create-menu-commands.ts"
  - "apps/web/src/lib/core/hotkey/hotkeys.ts"
  - "apps/web/src/lib/core/hotkey/types.ts"
  - "apps/web/src/lib/signals/hotkeyRoot.ts"
  - "apps/web/tests/functional/settings-navigation.spec.ts"
  - "apps/web/tests/functional/settings-navigation/launcher-fixture.tsx"
  - "docs/agent-guide/navigation.md"
  - "postmortems/2026/2026-12-09-pr462-keep-typed-letters-in-search-mode.md"
severity: user-facing
source: written
---

# fix(create-menu): keep typed letters in search mode

[#462](https://github.com/macro-inc/macro-internal/pull/462).

## Symptom

A letter such as D could create a document while the Create menu was in
Search mode. Letters could also disappear if typed before focus reached the
search box or when focus was on the dialog or Search mode switch.

## Root cause

The existing shortcut guard stopped as soon as the layout mounted. If the
command scope activated by C still owned dispatch, its separate create
registrations could handle letters even with an input focused. When a
noneditable menu control held focus, native typing had no search target.

## Fix

Let Search handle text before command dispatch throughout the open dialog.
Keep early text for the search box and route letters from launcher controls
that can hold focus. Let the focused search input perform its native edits.

## How it was found

The chord test forced the live Create command scope after mounting and
observed its Document callback on D. Chromium reproduced dropped letters
from the Search switch and the dialog.

## Prevention

The command regression covers key rollover during mount, the stale command
scope, and deliberate create actions. Chromium verifies trusted keys from
the Search switch and dialog in both themes.

## Prior art

- [#13832](https://github.com/macro-inc/macro/pull/13832) removed intended
  create chords in Search mode and guarded the pending layout window.
- [#247](https://github.com/macro-inc/macro-internal/pull/247) proposed
  buffering the keys intercepted before the layout mounted.
- [#397](https://github.com/macro-inc/macro-internal/pull/397) removed the
  first-open layout requests and visible fallback.
