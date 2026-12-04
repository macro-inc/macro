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
source: backfilled
---

# fix(notifications): preview project comments in place, at the comment

[#12565](https://github.com/macro-inc/macro/pull/12565), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Clicking a "commented" notification about a project in the Notifications view
left the view for the Tasks app, opened the project at the top of its
description instead of at the comment, and left the notification unread. Task
and document comments preview beside the list, land on the comment and are
marked read.

Three causes:

- The view kept projects out of its preview pane, so a project row fell back
  to a full open. That open went through the generic list path, which opens a
  project at its overview with no discussion target, and it returned before
  the row was marked seen. Home has previewed projects inline at their
  discussion message for a while, so this follows that precedent.
- A project's discussion never scrolled to a linked message anywhere, the
  Tasks route included: it highlighted the message and left it below the fold.
  Tasks and documents go through `EntityDiscussion`, which scrolls with
  `scrollToRenderedTarget`; projects render `EntityConversation` directly,
  whose thread scroller only works inside a channel.
- Project notifications opened from a stack item went through the legacy
  `initiative-view` route, which holds no claim for the project. With the
  project already open in another split, choosing one of its notifications
  replaced the Notifications pane with a blank redirect pane.

## Fix

```
row click (desktop)    before: onOpen -> Tasks app, overview, row unread
                       after:  preview pane -> ProjectDetail at discussionId, row seen
                               (another pane holds block:initiative:<id> -> bring it up)

shift-click (row)      openEntityInSplitFromUnifiedList
                       before: projectHostedContent(id, 'overview')
                       after:  projectHostedContent(id, 'overview', discussionId)

stack item, shift-click openNotification (project notifications)
or touch               before: component 'initiative-view~id~overview~msg'
                       after:  projectHostedContent(...), whose route claim the
                               router hands to a pane already showing the project

discussion target      before: highlighted only
                       after:  scrolled into view once per link or re-aim, after
                               the description above it has laid out
```

A project open in Tasks is identified by its route's claim
(`block:initiative:<id>`), not by a content instance, so the preview guard's
open-view lookup never sees it. The preview holds the same claim while it shows
a project (`useClaim`) and yields to another pane holding it, the way the guard
yields to any other open item: that pane comes forward with "Content already
open".

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/claimed-replace.test.ts`
- `apps/web/src/features/next-soup/utils.test.ts`
- `apps/web/src/features/notifications-inbox/browser-test/notifications-view.tsx`
- `apps/web/src/features/notifications-inbox/browser-test/project-preview.browser.e2e.ts`
- `apps/web/src/features/notifications-inbox/views/inbox-preview-target.test.ts`
- `apps/web/src/features/notifications-inbox/views/inbox-project-preview.test.tsx`
- `apps/web/src/features/notifications/tests/spreadsheet-comment-navigation.test.ts`
- `apps/web/src/features/projects/project-attachment.test.tsx`
- `apps/web/src/features/projects/project-collaboration.test.tsx`
- `apps/web/src/features/projects/project-description.test.tsx`
- `apps/web/src/features/suggestions/suggestion-actions.test.ts`
- `apps/web/src/features/tasks-view/route.test.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/Initiatives.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/ReplyTarget.test.tsx`

## Prior art

_not recorded_
