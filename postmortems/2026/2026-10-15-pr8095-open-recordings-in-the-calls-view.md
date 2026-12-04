---
pr: 8095
title: "fix(calls): open recordings in the calls view"
date: 2026-10-15
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/split-router/app-middleware.ts"
  - "apps/web/src/features/block-call/route-views.tsx"
  - "apps/web/src/features/block-call/views/CallDetailView.tsx"
  - "apps/web/src/features/calls-view/calls-hosted-content.ts"
  - "apps/web/src/features/calls-view/components/calls-sidebar.tsx"
  - "apps/web/src/features/calls-view/views/call-detail.tsx"
  - "apps/web/src/features/calls-view/views/calls-view.tsx"
  - "apps/web/src/features/drive-view/drive-hosted-content.ts"
  - "apps/web/src/features/drive-view/views/DriveCallDetail.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/routes/app-router-view.tsx"
  - "apps/web/src/routes/lazy-route-views.ts"
  - "apps/web/src/routes/routes.ts"
  - "docs/agent-guide/calls.md"
severity: user-facing
source: backfilled
---

# fix(calls): open recordings in the calls view

[#8095](https://github.com/macro-inc/macro/pull/8095), merged 2026-10-15.

## Symptom

_not recorded_

## Root cause

Opening a recording from Calls switched the user to Drive and lost the Calls navigation context.

## Fix

- Open recordings inside Calls with a `Calls > recording` breadcrumb on desktop and touch.
- Return to the existing list state through the breadcrumb or Calls sidebar.
- Share the recording viewer with Drive and preserve transcript targets, new-split actions, and older recording URLs.
- Update existing regression coverage and the Calls guide without adding test files.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/utils.test.ts`

## Prior art

_not recorded_
