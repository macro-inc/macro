---
pr: 5323
title: "fix: improve minimum width soup list ui"
date: 2026-07-31
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/SplitLayout.tsx"
  - "apps/web/src/components/app/split-layout/components/CollapsibleHeaderItem.tsx"
  - "apps/web/src/components/app/split-layout/components/CollapsibleItem.tsx"
  - "apps/web/src/components/app/split-layout/components/PopoverSplitRenderer.tsx"
  - "apps/web/src/components/app/split-layout/components/PreviewButton.tsx"
  - "apps/web/src/components/app/split-layout/components/PriorityCollapseOverflowSensor.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitHeader.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitToolbar.tsx"
  - "apps/web/src/components/app/split-layout/context.ts"
  - "apps/web/src/components/app/split-layout/layoutUtils.ts"
  - "apps/web/src/components/app/split-layout/previewController.ts"
  - "apps/web/src/components/app/split-layout/splitContentSizing.ts"
  - "apps/web/src/components/app/split-layout/tests/createPriorityCollapser.test.ts"
  - "apps/web/src/components/app/split-layout/tests/layoutManager.test.ts"
  - "apps/web/src/components/app/split-layout/tests/previewController.test.ts"
  - "apps/web/src/components/app/split-layout/utils/createHeaderCollapser.ts"
  - "apps/web/src/components/app/split-layout/utils/createPriorityCollapser.ts"
  - "apps/web/src/features/block-channel/component/Top.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/group-dropdown.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/inbox-selector.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-filters-bar.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-context-group.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-create-button.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/soup-view/views/companies/CompanyViewsMenu.tsx"
severity: user-facing
source: backfilled
---

# fix: improve minimum width soup list ui

[#5323](https://github.com/macro-inc/macro/pull/5323), merged 2026-07-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When in preview mode, we allow soup lists to get to a narrower width. We adjust the default Channel controller width to be this minimum width.

To accomplish this we refine the narrow width layout.

We also abstract our header collapser utility, so that the interface is more beautiful, and allowing it to be used in the split toolbar.

Now each independently constrained header or toolbar row owns one priority-collapse controller and one `PriorityCollapseOverflowSensor`. The sensor measures the row’s available space against the intrinsic width of its content.

Controls register through `CollapsibleHeaderItem` or `CollapsibleToolbarItem`:

```tsx
<CollapsibleToolbarItem id="views" priority={2}>
  {(isCollapsed) => (
    <CompanyViewsMenu hideLabel={isCollapsed()} />
  )}
</CollapsibleToolbarItem>
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/createPriorityCollapser.test.ts`
- `apps/web/src/components/app/split-layout/tests/layoutManager.test.ts`
- `apps/web/src/components/app/split-layout/tests/previewController.test.ts`

## Prior art

_not recorded_
