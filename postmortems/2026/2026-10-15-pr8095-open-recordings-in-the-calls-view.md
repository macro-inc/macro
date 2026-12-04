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
source: enriched
---

# fix(calls): open recordings in the calls view

[#8095](https://github.com/macro-inc/macro/pull/8095), merged 2026-10-15.

## Symptom

Opening a recording from Calls sent the user to Drive and lost the Calls navigation
context.

## Root cause

Recording navigation used the Drive route in the split router and lacked a detail host
in Calls.

## Fix

`apps/web/src/features/calls-view/calls-hosted-content.ts` and `views/call-detail.tsx`
host recordings inside Calls with a return path to the list. The split middleware maps
legacy recording URLs to Calls, and the recording viewer is shared with Drive.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/utils.test.ts` updates recording navigation coverage.

## Prior art

None found.
