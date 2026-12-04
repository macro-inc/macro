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
source: backfilled
---

# fix(web): show the task for Home activity newer than its comment notification

[#7301](https://github.com/macro-inc/macro/pull/7301), merged 2026-10-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Home could move a task into “Last few minutes” after your own activity while still labeling it with a week-old “Peter replied” notification and opening that old comment.

Use the merged Home row timestamp as the earliest notification that can supply a comment label or click target. If newer activity brought the row forward, or its newest outstanding notification has no supported comment description, show the document/task itself and open it without a comment target. Keep the full notification list for unread state and notification actions; a fresh comment can take over the row again.

Validation:
- Regression coverage for seen/unseen old comments, unread preservation, a fresh reply taking over, unsupported events, and inline/split navigation.
- `just check` and frontend TypeScript checking.
- Browser verification against dev with browser-local activity cache changes: the existing reply row became the document title, opened without a comment target, and regained its reply label/target after restoring the original activity time.

This PR changes Home notification presentation and targeting only; editor sync activity generation is unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/home/components/home-press.test.tsx`
- `apps/web/src/features/home/queries/use-home-query.test.ts`
- `apps/web/src/features/next-soup/utils.test.ts`

## Prior art

_not recorded_
