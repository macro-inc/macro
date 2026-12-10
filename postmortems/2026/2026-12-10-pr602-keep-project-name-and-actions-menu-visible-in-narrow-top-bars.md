---
pr: 602
title: "fix(projects): keep project name and actions menu visible in narrow top bars"
date: 2026-12-10
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/components/entity-detail/EntityDetailTopBar.tsx"
  - "apps/web/src/components/entity-detail/detail-top-bar-collapse.ts"
  - "apps/web/src/components/entity-detail/detail-top-bar-collapse.test.ts"
  - "apps/web/src/features/projects/views/project-detail-header.tsx"
  - "apps/web/src/features/projects/views/shared/project-title-parts.tsx"
  - "postmortems/2026/2026-12-10-pr602-keep-project-name-and-actions-menu-visible-in-narrow-top-bars.md"
severity: user-facing
source: written
---

# fix(projects): keep project name and actions menu visible in narrow top bars

[#602](https://github.com/macro-inc/macro-internal/pull/602).

## Symptom

Opening a project in a 50/50 split at 1440 px wide, or alone in a narrow desktop window, crushed the project name in the top bar to 0 px and clipped the Project actions (`...`) button outside the breadcrumb container so it could not be seen or clicked.

## Root cause

`EntityDetailTopBar` collapsed section tabs at a fixed 600 px width (`COMPACT_NAVIGATION_WIDTH = 600`) and relied on `HeaderActionButton`'s `@max-[600px]/split-header` breakpoint for action labels. After the project top bar gained the Time tab, Files tab, and Ask Macro button, widths in the ~625–720 px range (including a 1440 px 50/50 split) stayed above 600 px with all tab and action labels expanded, leaving no width for the project name or its trailing actions menu inside `<nav class="overflow-hidden">`. Even below 600 px (~400 px wide), the non-shrinking return breadcrumb (`All projects`) and secondary copy-link button still starved the title and clipped the actions button.

## Fix

Replaced the fixed 600 px breakpoint in `EntityDetailTopBar` with measured priority collapse (`PriorityCollapseOverflowSensor` with `truncateAsLastResort` and `createDetailTopBarCollapse`), following `DesktopChannelDetailTopBar`'s sensor pattern and `DriveRedesignHeader`'s progressive collapse order. When the bar would overflow, it yields space in order — header action labels via `group/header-labels` (`data-labels-hidden`, aligned with `HeaderActionButton`'s `@max-[600px]/split-header` rule so widening across 600 px stays monotonic), section tabs to icons, the secondary copy-link button on `ShareTrigger`, and the return breadcrumb (`data-compact`) — before ellipsizing the project name. Marked the project icon `shrink-0` and name `min-w-0` in `ProjectTitleLabel` so the trailing actions button stays visible beside the truncated name.

## How it was found

Observed during split-view testing on dev at 1440 px wide and reproduced across split and standalone narrow desktop widths.

## Prevention

Added headless priority-collapse unit tests in `apps/web/src/components/entity-detail/detail-top-bar-collapse.test.ts` verifying monotonic collapse across the 600 px action-label container query, the full collapse and reverse-expansion cascade before last-resort truncation, and reactive registration/cleanup of conditional collapse items.

## Prior art

- [#9201](https://github.com/macro-inc/macro/pull/9201): Added the original fixed 600 px `COMPACT_NAVIGATION_WIDTH` threshold to `EntityDetailTopBar` before Time, Files, and Ask Macro were added.
- [#11250](https://github.com/macro-inc/macro/pull/11250): Added `data-compact` return-breadcrumb compaction in `EntityDetailTopBar` and `TasksHeader` for phones.
- [#6966](https://github.com/macro-inc/macro/pull/6966): Moved `DesktopChannelDetailTopBar` onto `PriorityCollapseOverflowSensor` so tabs and action labels collapse before the title truncates.
- [#5531](https://github.com/macro-inc/macro/pull/5531): Added `truncateAsLastResort` to `PriorityCollapseOverflowSensor` so titles ellipsize cleanly instead of clipping mid-glyph.
- [#13717](https://github.com/macro-inc/macro/pull/13717): Added progressive collapse (`shareLabel` → `copyLink` → `crumbs`) to `DriveRedesignHeader`.
- [#13407](https://github.com/macro-inc/macro/pull/13407): Kept compact header steps inside the measured collapse sequence so labels do not pop back in as panes narrow.
