---
pr: 8074
title: "fix(drive): open new and existing files, databases and forms inline in Drive"
date: 2026-10-15
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/Launcher.test.tsx"
  - "apps/web/src/features/command/Launcher.tsx"
  - "apps/web/src/features/command/types.ts"
  - "apps/web/src/features/drive-view/components/DriveDetailView.tsx"
  - "apps/web/src/features/drive-view/context/drive-context.tsx"
  - "apps/web/src/features/drive-view/drive-create-menu.test.tsx"
  - "apps/web/src/features/drive-view/drive-create-menu.tsx"
  - "apps/web/src/features/drive-view/drive-detail-navigation.tsx"
  - "apps/web/src/features/drive-view/drive-host-actions.ts"
  - "apps/web/src/features/drive-view/primitives/drive-detail-trail.test.ts"
  - "apps/web/src/features/drive-view/primitives/drive-detail-trail.ts"
  - "apps/web/src/features/drive-view/primitives/drive-route-schema.ts"
  - "apps/web/src/features/drive-view/primitives/drive-route.ts"
  - "apps/web/src/routes/routes.ts"
  - "docs/AGENT_GUIDE/databases.md"
  - "docs/AGENT_GUIDE/documents.md"
  - "docs/AGENT_GUIDE/forms.md"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: enriched
---

# fix(drive): open new and existing files, databases and forms inline in Drive

[#8074](https://github.com/macro-inc/macro/pull/8074), merged 2026-10-15.

## Symptom

Creating or opening certain Drive items took the user out of the inline Drive detail flow.

## Root cause

`Launcher.tsx` owned the post-create split navigation, and Drive's detail target model primarily handled documents.

## Fix

`Launcher.tsx` accepts an `OpenCreatedItem` callback from Drive and falls back to a split if the callback declines. `drive-detail-navigation.tsx` and `DriveDetailView.tsx` route databases and forms through inline live-block previews alongside documents.

## How it was found

_not recorded_

## Prevention

`Launcher.test.tsx`, `drive-create-menu.test.tsx`, and `drive-detail-trail.test.ts` cover post-create navigation and Drive detail targets.

## Prior art

None found.
