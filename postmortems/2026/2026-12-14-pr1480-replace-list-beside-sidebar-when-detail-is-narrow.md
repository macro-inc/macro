---
pr: 1480
title: "fix(passwords): replace the list beside the sidebar when detail is narrow"
date: 2026-12-14
area: "passwords"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ViewShell.tsx"
  - "apps/web/src/components/view-shell/view-shell-layout.ts"
  - "apps/web/src/features/passwords/views/vault-search.tsx"
  - "apps/web/src/features/passwords/views/vault-view.tsx"
  - "apps/web/src/lib/core/component/Resize/Resize.tsx"
  - "apps/web/src/lib/core/component/Resize/index.ts"
  - "apps/web/src/lib/core/component/Resize/types.ts"
  - "apps/web/tests/functional/passwords-detail-layout.spec.ts"
  - "apps/web/tests/functional/passwords-detail-layout/fixture.tsx"
  - "apps/web/tests/functional/passwords-detail-layout/index.html"
  - "apps/web/tests/functional/vite.config.ts"
  - "postmortems/2026/2026-12-14-pr1480-replace-list-beside-sidebar-when-detail-is-narrow.md"
severity: user-facing
source: written
---

# fix(passwords): replace the list beside the sidebar when detail is narrow

[#1480](https://github.com/macro-inc/macro-internal/pull/1480).

## Symptom

Opening a Passwords item at split-pane widths between `721px` and `925px`
rendered the detail view directly on top of both the docked Passwords sidebar
and the `All items` list header with a transparent background, causing both
layers to bleed through each other.

## Root cause

Passwords configures `ViewShell.Root` with `detail.whenNarrow: 'replace'`.
`canFitInlineDetail()` requires `aside.min (224) + main.min (320) + detail.min
(380) + 2px gutters = 926px`, while `atLayoutBreakpoint()` switches the sidebar
to a drawer only at `<= 720px`. Between `721px` and `925px`, `ViewShell.Aside`
remained docked while `detail.placement()` fell back to `'replace'`.

In `apps/web/src/components/view-shell/ViewShell.tsx`, `ViewShell.Detail`'s
`replace` branch rendered `<div class="absolute inset-0 z-10 min-h-0 min-w-0">`
with no opaque background class (`bg-panel`), covering the full `ViewShell.Root`
including the docked sidebar, while `ViewShell.Main` (holding `ListHeader` on
desktop and `ViewShell.TopBar` on touch) stayed mounted, visible, and non-inert
underneath.

## Fix

Collapsed `ViewShell.Main` (`collapsed={replacedByDetail}`, `inert`,
`aria-hidden`, and inactive `FloatRegionScope`) whenever
`detail.placement() === 'replace'`, and unified `ViewShell.Detail`'s `inline`
and `replace` placements into a single opaque `bg-panel` `Resize.Panel` that
fills the main area beside any docked sidebar (or the full width at `<= 720px`
and mobile) without remounting children across `inline <-> replace` resizes.
Exposed `hasPanel` on `ResizeZoneContext` so `ViewShell.Main` registers at the
right slot regardless of mount or uncollapse order. Updated `VaultView` to clear
selection when picking a sidebar filter in `replace` mode and to apply the
detail's left divider only in `inline` placement.

## How it was found

Visual inspection of a split-pane Passwords detail view showing the transparent
detail surface overlapping the sidebar and list header.

## Prevention

Added Playwright functional regression tests in
`apps/web/tests/functional/passwords-detail-layout.spec.ts` covering `820px`
split-pane (dark and light), sidebar collapse (`replace -> inline`), widening
from `600px` to `1280px` (`[Aside, Main, Detail]` order), `1280px` wide desktop,
and `390x844` mobile (dark and light), asserting an opaque detail background,
collapsed main pane, zero aside/detail overlap, and sidebar filter navigation
out of `replace` mode.

## Prior art

- [#621](https://github.com/macro-inc/macro-internal/pull/621) (`2026-12-10-pr621-open-record-details-beside-panes-from-900px.md`): detail pane whose inline-fit width exceeded common split-pane widths fell back to covering underlying controls instead of fitting cleanly.
- [macro-inc/macro#13398](https://github.com/macro-inc/macro/pull/13398) (`2026-12-03-pr13398-close-record-details-when-another-split-narrows.md`): narrowing a split below a detail panel's inline-fit threshold covered still-rendered controls unless narrow presentation coordinated with the pane.
- [macro-inc/macro#9297](https://github.com/macro-inc/macro/pull/9297) (`2026-11-02-pr9297-paint-unavailable-preview-sheets-opaque.md`): covering layer rendered without an opaque background fill let underlying content bleed through.
