---
pr: 6953
title: "fix(web): eagerly import new app route views"
date: 2026-09-24
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/tests/app-route-isolation.test.ts"
  - "apps/web/src/features/channels-view/route.tsx"
  - "apps/web/src/features/drive-view/route.tsx"
  - "apps/web/src/features/email-view/route.tsx"
  - "apps/web/src/features/inbox-view/route.tsx"
  - "apps/web/src/features/tasks-view/route.tsx"
severity: user-facing
source: enriched
---

# fix(web): eagerly import new app route views

[#6953](https://github.com/macro-inc/macro/pull/6953), merged 2026-09-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The Inbox, Channels, Drive, Email, and Tasks `route.tsx` modules switch their route views from lazy imports to static imports. The route isolation assertion is scoped to the views that still load lazily.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/app/split-layout/tests/app-route-isolation.test.ts` updates the mock modules and assertion for the remaining lazy route imports.

## Prior art

None found.
