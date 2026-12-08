---
pr: 7044
title: "fix(home): retire the Assistant home and mount Home at /home"
date: 2026-09-26
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/GlobalHotkeys.tsx"
  - "apps/web/src/components/app/app-sidebar/sidebar.tsx"
  - "apps/web/src/components/app/mobile/MobilePageActionRow.test.tsx"
  - "apps/web/src/components/app/mobile/MobilePageCreateButton.test.tsx"
  - "apps/web/src/components/app/mobile/MobilePageCreateButton.tsx"
  - "apps/web/src/components/app/mobile/mobile-dock-views.ts"
  - "apps/web/src/components/app/mobile/mobile-nav-views.ts"
  - "apps/web/src/components/app/mobile/mobile-page-create-action.ts"
  - "apps/web/src/components/app/sidebar-next/nav-items.ts"
  - "apps/web/src/components/app/sidebar-next/queries/use-sidebar-unread.test.ts"
  - "apps/web/src/components/app/sidebar-next/queries/use-sidebar-unread.ts"
  - "apps/web/src/components/app/split-layout/SplitButtons.tsx"
  - "apps/web/src/components/app/split-layout/componentRegistry.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitHeader.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/layoutUtils.ts"
  - "apps/web/src/components/app/split-layout/split-router/app-middleware.ts"
  - "apps/web/src/components/app/split-layout/split-router/app-routes.ts"
  - "apps/web/src/components/app/split-layout/split-router/legacy-route.ts"
  - "apps/web/src/components/app/split-layout/tests/activity-registration.test.tsx"
  - "apps/web/src/components/app/split-layout/tests/app-route-isolation.test.ts"
  - "apps/web/src/components/app/split-layout/tests/layoutManager.test.ts"
  - "apps/web/src/components/app/split-layout/tests/splitFocusTracker.test.ts"
  - "apps/web/src/components/view-shell/ViewShell.test.tsx"
  - "apps/web/src/features/activity/route.tsx"
  - "apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx"
  - "apps/web/src/features/block-calendar/CalendarBlockAdapter.tsx"
  - "apps/web/src/features/block-email/use-email-list-navigation.test.ts"
  - "apps/web/src/features/block-email/use-email-list-navigation.ts"
  - "apps/web/src/features/calendar-view/calendar-view.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchInput.tsx"
  - "apps/web/src/features/companies/route.tsx"
  - "apps/web/src/features/entity/tests/entity-icon.test.tsx"
  - "apps/web/src/features/home/components/HomeChatStart.test.tsx"
  - "apps/web/src/features/home/components/HomeChatStart.tsx"
  - "apps/web/src/features/home/components/HomeDateGroupHeader.tsx"
  - "apps/web/src/features/home/components/HomeEmptyState.tsx"
  - "apps/web/src/features/home/components/HomeEntityDetailRouteView.tsx"
  - "apps/web/src/features/home/components/HomeEntityIcon.tsx"
  - "apps/web/src/features/home/components/HomeFilters.tsx"
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/home/components/HomeListEntity.tsx"
  - "apps/web/src/features/home/components/HomeListLayout.tsx"
  - "apps/web/src/features/home/components/HomeReturnBreadcrumb.tsx"
  - "apps/web/src/features/home/components/HomeTabs.tsx"
  - "apps/web/src/features/home/components/home-press.test.tsx"
  - "apps/web/src/features/home/components/home-start-layout.tsx"
  - "apps/web/src/features/home/core/type-selection.test.ts"
  - "apps/web/src/features/home/core/type-selection.ts"
  - "apps/web/src/features/home/home-calendar-preview.ts"
  - "apps/web/src/features/home/home-examples.tsx"
  - "apps/web/src/features/home/home-facets.ts"
  - "apps/web/src/features/home/home-hub.tsx"
  - "apps/web/src/features/home/home-prefs-context.test.tsx"
  - "apps/web/src/features/home/home-prefs.test.ts"
  - "apps/web/src/features/home/home-prefs.ts"
  - "apps/web/src/features/home/home-preview-navigation.ts"
  - "apps/web/src/features/home/home-route-schema.ts"
  - "apps/web/src/features/home/home-route.ts"
  - "apps/web/src/features/home/home-tab-search.ts"
  - "apps/web/src/features/home/home-view-context.tsx"
  - "apps/web/src/features/home/home-view.tsx"
  - "apps/web/src/features/home/home.tsx"
  - "apps/web/src/features/home/inbox-start.tsx"
  - "apps/web/src/features/home/index.ts"
  - "apps/web/src/features/home/persistence.ts"
  - "apps/web/src/features/home/queries/home-date-buckets.test.ts"
  - "apps/web/src/features/home/queries/home-date-buckets.ts"
  - "apps/web/src/features/home/queries/home-item-filter.test.ts"
  - "apps/web/src/features/home/queries/home-item-filter.ts"
  - "apps/web/src/features/home/queries/home-pagination.ts"
  - "apps/web/src/features/home/queries/home-query.ts"
  - "apps/web/src/features/home/queries/home-results.test.ts"
  - "apps/web/src/features/home/queries/home-results.ts"
  - "apps/web/src/features/home/queries/home-search.ts"
  - "apps/web/src/features/home/queries/use-home-query.test.ts"
  - "apps/web/src/features/home/queries/use-home-query.ts"
  - "apps/web/src/features/home/queries/use-home-unread.test.ts"
  - "apps/web/src/features/home/route.tsx"
  - "apps/web/src/features/home/types.ts"
  - "apps/web/src/features/home/use-home-recommendations.ts"
  - "apps/web/src/features/inbox-view/inbox-tab-search.ts"
  - "apps/web/src/features/inbox-view/route.tsx"
  - "apps/web/src/features/inbox-view/types.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/features/next-soup/actions/use-block-entity-commands.ts"
  - "apps/web/src/features/next-soup/route.tsx"
  - "apps/web/src/features/next-soup/sidebar/soup-filter-presets.test.ts"
  - "apps/web/src/features/next-soup/sidebar/soup-filter-presets.ts"
  - "apps/web/src/features/next-soup/soup-view/empty-states.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-filters-bar.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-context-sort.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/use-filter-refinements.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-create-button.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-tabs.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
paths_total: 123
severity: user-facing
source: enriched
---

# fix(home): retire the Assistant home and mount Home at /home

[#7044](https://github.com/macro-inc/macro/pull/7044), merged 2026-09-26.

## Symptom

The sidebar's Home opened the inbox route while the Home route still served the retired Assistant view.

## Root cause

The sidebar, component registry, and navigation used separate inbox and legacy home IDs.

## Fix

Remove the old Assistant surface. Rename the inbox workspace to Home, use the Home route and IDs in navigation and persistence, and update the view documentation.

## How it was found

_not recorded_

## Prevention

Update route and navigation coverage, including `apps/web/tests/e2e/local-sidebar.spec.ts` and the Home view tests.

## Prior art

None found.
