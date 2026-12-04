---
pr: 7301
title: "fix(web): show the task for Home activity newer than its comment notification"
date: 2026-10-01
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/types/notification.ts"
  - "apps/web/src/features/home/components/home-press.test.tsx"
  - "apps/web/src/features/home/queries/use-home-query.test.ts"
  - "apps/web/src/features/home/queries/use-home-query.ts"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/notifications/document-comment-notification.ts"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: enriched
---

# fix(web): show the task for Home activity newer than its comment notification

[#7301](https://github.com/macro-inc/macro/pull/7301), merged 2026-10-01.

## Symptom

New activity on a Home task could retain a week-old reply label and open the old comment.

## Root cause

The row timestamp used merged activity while comment selection still considered any outstanding comment.

## Fix

Attach the merged row timestamp as a display cutoff in `use-home-query.ts`. Use it to resolve the label and click target and keep the full notification list for unread state and actions.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/home/queries/use-home-query.test.ts` and `components/home-press.test.tsx` cover stale and fresh comments, unread preservation, and opening without the stale target.

## Prior art

None found.
