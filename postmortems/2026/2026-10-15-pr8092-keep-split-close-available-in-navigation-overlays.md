---
pr: 8092
title: "fix(view-shell): keep split close available in navigation overlays"
date: 2026-10-15
area: "view-shell"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/README.md"
  - "apps/web/src/components/view-shell/ViewShell.test.tsx"
  - "apps/web/src/components/view-shell/ViewShell.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(view-shell): keep split close available in navigation overlays

[#8092](https://github.com/macro-inc/macro/pull/8092), merged 2026-10-15.

## Symptom

With three splits open, a narrow split's navigation overlay could hide every control for closing that split.

## Root cause

`ViewSidebarCloseButton` in `ViewShell.tsx` hid itself in overlay mode while the overlay covered and disabled the main header close control.

## Fix

The sidebar uses `SplitPanel.CloseButton` directly in docked and overlay navigation. Closing follows the owning split's existing eligibility.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/view-shell/ViewShell.test.tsx` checks close availability, owning-split activation, and non-closable splits at 400, 600, and 720 pixels.

## Prior art

None found.
