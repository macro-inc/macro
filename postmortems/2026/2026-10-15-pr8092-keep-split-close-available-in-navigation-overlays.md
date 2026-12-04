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
source: backfilled
---

# fix(view-shell): keep split close available in navigation overlays

[#8092](https://github.com/macro-inc/macro/pull/8092), merged 2026-10-15.

## Symptom

_not recorded_

## Root cause

With three splits open, a split commonly falls below the 720px sidebar breakpoint. Opening navigation then removed the sidebar's split-close button while covering and disabling the main header's close button, so the split could not be closed without hiding navigation first.

## Fix

- Reuse the existing `SplitPanel.CloseButton` in both docked sidebars and narrow navigation overlays. Split ownership and close eligibility remain unchanged.
- Add regression coverage at 400px, 600px, and 720px for close availability, owning-split activation, and non-closable splits.
- Update the ViewShell README and navigation guide to describe closing directly from an open navigation overlay.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/ViewShell.test.tsx`

## Prior art

_not recorded_
