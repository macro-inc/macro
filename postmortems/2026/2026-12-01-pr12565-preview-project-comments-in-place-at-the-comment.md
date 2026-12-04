---
pr: 12565
title: "fix(notifications): preview project comments in place, at the comment"
date: 2026-12-01
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/previewTarget.ts"
  - "apps/web/src/components/app/split-layout/tests/claimed-replace.test.ts"
  - "apps/web/src/features/home/home-route.ts"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/notifications-inbox/browser-test/notifications-view.tsx"
  - "apps/web/src/features/notifications-inbox/browser-test/project-preview.browser.e2e.ts"
  - "apps/web/src/features/notifications-inbox/views/inbox-preview-target.test.ts"
  - "apps/web/src/features/notifications-inbox/views/inbox-preview-target.ts"
  - "apps/web/src/features/notifications-inbox/views/inbox-project-preview.test.tsx"
  - "apps/web/src/features/notifications-inbox/views/inbox-project-preview.tsx"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "apps/web/src/features/notifications/notification-navigation.ts"
  - "apps/web/src/features/notifications/tests/spreadsheet-comment-navigation.test.ts"
  - "apps/web/src/features/projects/open-project.ts"
  - "apps/web/src/features/projects/project-attachment.test.tsx"
  - "apps/web/src/features/projects/project-collaboration.test.tsx"
  - "apps/web/src/features/projects/project-collaboration.tsx"
  - "apps/web/src/features/projects/project-content.ts"
  - "apps/web/src/features/projects/project-description.test.tsx"
  - "apps/web/src/features/projects/project-description.tsx"
  - "apps/web/src/features/projects/project-detail.tsx"
  - "apps/web/src/features/suggestions/suggestion-actions.test.ts"
  - "apps/web/src/features/suggestions/suggestion-actions.ts"
  - "apps/web/src/features/tasks-view/route.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/Initiatives.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ReplyTarget.test.tsx"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: enriched
---

# fix(notifications): preview project comments in place, at the comment

[#12565](https://github.com/macro-inc/macro/pull/12565), merged 2026-12-01.

## Symptom

A project comment notification could leave Notifications, open the top of the project overview, and stay unread.

## Root cause

Notifications excluded projects from inline preview, so the generic open path lacked the discussion target and returned before marking the row seen. The project discussion also highlighted a linked message without scrolling to it.

## Fix

`inbox-preview-target.ts` allows project previews. `previewTarget.ts` and `next-soup/utils.ts` share project discussion targeting, and the project discussion scrolls to the linked comment.

## How it was found

_not recorded_

## Prevention

`notifications-inbox/browser-test/project-preview.browser.e2e.ts` and `views/inbox-project-preview.test.tsx` cover the preview path. Project collaboration and description tests cover discussion behavior.

## Prior art

- [#9447](https://github.com/macro-inc/macro/pull/9447): Earlier inline project preview from unread notifications in Home.
