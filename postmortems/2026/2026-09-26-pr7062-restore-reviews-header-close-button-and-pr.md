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
source: backfilled
---

# fix(web): restore Reviews header close button and PR notifications

[#7062](https://github.com/macro-inc/macro/pull/7062), merged 2026-09-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Add the split close button to the docked Reviews sidebar header, matching the other view sidebars.
- Attach entity notifications to Reviews rows so unread state and local overrides apply to pull requests.
- Render virtualized review rows directly.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/reviews-view/queries/use-reviews-query.test.ts`

## Prior art

_not recorded_
