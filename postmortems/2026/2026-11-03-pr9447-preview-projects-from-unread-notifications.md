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
source: backfilled
---

# fix(home): preview projects from unread notifications

[#9447](https://github.com/macro-inc/macro/pull/9447), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

Clicking a project notification in Home opened the Tasks workspace instead of previewing the project.

[Task](https://macro.com/app/task/01a1a291-c092-7f52-b715-57d493e05841)

[Agent session](https://macro.com/app/agent/34379553-4ac9-58c2-a6ee-e48466b3b11f)

## Fix

- Preview the existing project Overview within Home, preserving its controls, tabs, and return breadcrumb.
- Carry discussion targets through the Home URL and re-aim repeated clicks without discarding an unsent reply.
- Preserve full project navigation for touch and explicit split activation.

[Before](https://gab-dev.tail90e751.ts.net/schedule/before.png) · [After](https://gab-dev.tail90e751.ts.net/schedule/after.png)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/utils.test.ts`
- `apps/web/src/features/projects/project-collaboration.test.tsx`

## Prior art

_not recorded_
