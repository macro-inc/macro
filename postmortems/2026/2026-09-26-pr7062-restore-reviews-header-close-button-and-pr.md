---
pr: 7062
title: "fix(web): restore Reviews header close button and PR notifications"
date: 2026-09-26
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/reviews-view/components/ReviewsList.tsx"
  - "apps/web/src/features/reviews-view/components/ReviewsSidebar.tsx"
  - "apps/web/src/features/reviews-view/queries/use-reviews-query.test.ts"
  - "apps/web/src/features/reviews-view/queries/use-reviews-query.ts"
severity: user-facing
source: enriched
---

# fix(web): restore Reviews header close button and PR notifications

[#7062](https://github.com/macro-inc/macro/pull/7062), merged 2026-09-26.

## Symptom

The docked Reviews sidebar lacked a close button, and pull request rows did not reflect unread notifications.

## Root cause

The sidebar header omitted the split close control, and the query did not attach entity notifications to Reviews rows.

## Fix

Add the close button in `ReviewsSidebar.tsx` and adapt notifications and local overrides in `use-reviews-query.ts`. Render virtualized rows directly in `ReviewsList.tsx`.

## How it was found

_not recorded_

## Prevention

Test notification adaptation and local overrides in `apps/web/src/features/reviews-view/queries/use-reviews-query.test.ts`.

## Prior art

- [#7021](https://github.com/macro-inc/macro/pull/7021): previously changed the virtualized Reviews row guard.
