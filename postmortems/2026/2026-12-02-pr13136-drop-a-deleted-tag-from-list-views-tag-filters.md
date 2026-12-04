---
pr: 13136
title: "fix(filters): drop a deleted tag from list views' tag filters"
date: 2026-12-02
area: "filters"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/activity-filters-adapter.test.ts"
  - "apps/web/src/features/crm/activity-filters-adapter.tsx"
  - "apps/web/src/features/drive-view/drive-view.tsx"
  - "apps/web/src/features/email-view/email-search-navigation.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/property/tags/drop-deleted-tags.test.ts"
  - "apps/web/src/features/property/tags/drop-deleted-tags.ts"
  - "apps/web/src/features/tasks-view/route.test.tsx"
  - "apps/web/src/features/tasks-view/tasks-view-context.tsx"
  - "apps/web/src/lib/core/internal/browser-test/list-filter-adapters.tsx"
  - "apps/web/src/lib/core/internal/browser-test/vite.config.ts"
severity: user-facing
source: backfilled
---

# fix(filters): drop a deleted tag from list views' tag filters

[#13136](https://github.com/macro-inc/macro/pull/13136), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Tasks, Email, Drive and CRM activity keep selected tag ids in their shared `tags` facet. A tag deleted while selected (here, in another tab or by a teammate) stayed in the selection and the Filter count until reload. It no longer filtered, because `tagFacetOption` resolves an id the listed tag sets lack to no clause. On dev, a throwaway tag selected in Tasks and then deleted from Settings in a second split left the badge at 4 (3 status filters plus the tag) after the tag list had refreshed without it. The Search view already drops a deleted tag (#10737).

## Fix

`useDropDeletedTags` (`features/property/tags/drop-deleted-tags.ts`) applies the Search view's rule. A selected tag is dropped once a settled tag list, updated after it was selected in that view, lacks it. A list older than the selection is refetched instead, at most once per list version, so a refetch that brings nothing newer (offline, a failed request) isn't repeated.

Each view mounts it once, where its state lives, and writes the drop without the side effects of a person's change:

- **Tasks** (`tasks-view-context.tsx`): writes the facets store without `setFacets`, which closes the open task.
- **Email** (`email-view-context.tsx`): same, without `closeThread`.
- **Drive** (`drive-view.tsx`): `view.update(..., { replace: true })`, as the unavailable-folder correction there does. That replaces the history entry instead of pushing one, so Back can't re-add the deleted id, and it leaves the list and any open item alone.
- **CRM activity** (`createCrmActivityFilters`): a store write, ahead of the Email tab branch so every tab is covered.

Saved views keep their stored tags: the drop is off while a Tasks or Email saved view shows. Drive and CRM activity have no saved views.

One difference from the Search view: these facets store bare option ids, not the owning set. So any id missing from the listed sets is judged, not only own-set ones. Nothing is lost: such an id already can't filter in these views, and only inflated the count.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/activity-filters-adapter.test.ts`
- `apps/web/src/features/email-view/email-search-navigation.test.tsx`
- `apps/web/src/features/email-view/email-view-context.test.tsx`
- `apps/web/src/features/property/tags/drop-deleted-tags.test.ts`
- `apps/web/src/features/tasks-view/route.test.tsx`
- `apps/web/src/lib/core/internal/browser-test/list-filter-adapters.tsx`
- `apps/web/src/lib/core/internal/browser-test/vite.config.ts`

## Prior art

_not recorded_
