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
source: enriched
---

# fix(filters): drop a deleted tag from list views' tag filters

[#13136](https://github.com/macro-inc/macro/pull/13136), merged 2026-12-02.

## Symptom

A deleted tag could stay selected and inflate the Filters badge in Tasks, Email, Drive, or CRM until reload.

## Root cause

The shared tag facet retained the selected ID even after tag resolution failed, so the ID remained visible in filter state without generating a clause.

## Fix

`drop-deleted-tags.ts` clears selections missing from a settled list newer than the pick. The owning views apply the cleanup without closing their current details, and older lists get a bounded refetch.

## How it was found

A dev reproduction showed the Tasks filter badge still counting a tag deleted in another split.

## Prevention

`apps/web/src/features/property/tags/drop-deleted-tags.test.ts` covers stale and fresh tag lists, with integration changes in Tasks, Email, and CRM tests.

## Prior art

- [#10737](https://github.com/macro-inc/macro/pull/10737): Established the deleted-tag rule in Search.
