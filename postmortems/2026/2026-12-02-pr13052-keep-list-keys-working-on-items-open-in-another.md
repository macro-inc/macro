---
pr: 13052
title: "fix(previews): keep list keys working on items open in another split"
date: 2026-12-02
area: "previews"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/channels-view-context.test.tsx"
  - "apps/web/src/features/channels-view/channels-view-context.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/email-view-context.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/email-view/queries/use-reminder-email-source.test.ts"
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.test.ts"
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.ts"
  - "apps/web/src/features/home/home-view-context.test.tsx"
  - "apps/web/src/features/home/home-view-context.tsx"
  - "apps/web/src/features/tasks-view/components/TasksDetailView.test.tsx"
  - "apps/web/src/features/tasks-view/components/TasksDetailView.tsx"
  - "apps/web/src/features/tasks-view/tasks-view-context.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(previews): keep list keys working on items open in another split

[#13052](https://github.com/macro-inc/macro/pull/13052), merged 2026-12-02.

## Symptom

Arrow keys or j and k could stop working after list selection reached an item open in another split.

## Root cause

The preview guard activated the other split while keyboard focus remained in the list, so the list's split-scoped bindings stopped receiving keys.

## Fix

Pass `keepActive` when previews follow keyboard movement in the affected list hosts. Keep the current split active so list navigation continues.

## How it was found

_not recorded_

## Prevention

Cover keyboard following and split retention in `channels-view-context.test.tsx`, `email-view-context.test.tsx`, `home-view-context.test.tsx`, and `TasksDetailView.test.tsx`.

## Prior art

- [#6579](https://github.com/macro-inc/macro/pull/6579): introduced the duplicate-entity prevention behavior.
