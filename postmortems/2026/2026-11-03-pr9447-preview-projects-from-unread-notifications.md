---
pr: 9447
title: "fix(home): preview projects from unread notifications"
date: 2026-11-03
area: "home"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/previewTarget.ts"
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/home/components/HomeProjectPreview.tsx"
  - "apps/web/src/features/home/home-preview-navigation.ts"
  - "apps/web/src/features/home/home-route-schema.ts"
  - "apps/web/src/features/home/home-route.ts"
  - "apps/web/src/features/home/home-view-context.tsx"
  - "apps/web/src/features/home/home-view.tsx"
  - "apps/web/src/features/home/route-views.tsx"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/projects/project-collaboration.test.tsx"
  - "apps/web/src/features/projects/project-collaboration.tsx"
  - "apps/web/src/features/projects/project-detail.tsx"
  - "apps/web/src/lib/core/messages/EntityConversation.tsx"
  - "docs/agent-guide/home.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(home): preview projects from unread notifications

[#9447](https://github.com/macro-inc/macro/pull/9447), merged 2026-11-03.

## Symptom

Clicking a project notification in Home took the user to Tasks without opening the project preview.

## Root cause

The Home preview target did not represent initiative rows or their discussion notification target.

## Fix

Add an initiative preview target in `previewTarget.ts` and render the shared project Overview in Home. Preserve the discussion ID and route repeated clicks to the existing preview while retaining full navigation for touch or explicit split activation.

## How it was found

_not recorded_

## Prevention

Add project target and discussion coverage in `next-soup/utils.test.ts` and `features/projects/project-collaboration.test.tsx`.

## Prior art

- [#9114](https://github.com/macro-inc/macro/pull/9114): Added projects with live notifications to the Home feed.
