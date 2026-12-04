---
pr: 8013
title: "fix(settings): only allow sidebar collapse at narrow widths"
date: 2026-10-13
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ViewShell.test.tsx"
  - "apps/web/src/components/view-shell/ViewShell.tsx"
  - "apps/web/src/features/settings/Settings.tsx"
  - "docs/AGENT_GUIDE/navigation.md"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(settings): only allow sidebar collapse at narrow widths

[#8013](https://github.com/macro-inc/macro/pull/8013), merged 2026-10-13.

## Symptom

Hiding the Settings sidebar on a wide pane could leave settings pages without navigation.

## Root cause

The wide-layout pin in `ViewShell.tsx` applied only to `asideRequired` surfaces, so Settings honored the collapsed preference.

## Fix

Add `asidePinned` to `ViewShell.Root` and enable it in `Settings.tsx`. Keep navigation docked in wide layouts while allowing the narrow overlay to open and close.

## How it was found

_not recorded_

## Prevention

Add pinned navigation cases in `apps/web/src/components/view-shell/ViewShell.test.tsx`.

## Prior art

- [#6612](https://github.com/macro-inc/macro/pull/6612): Earlier fix to how narrow sidebar visibility affects the wide layout preference.
