---
pr: 13576
title: "fix(notifications): land on the comment in a split already showing the item"
date: 2026-12-04
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/createPreviewSelectionGuard.test.tsx"
  - "apps/web/src/components/app/createPreviewSelectionGuard.ts"
  - "apps/web/src/features/notifications-inbox/browser-test/notifications-view.tsx"
  - "apps/web/src/features/notifications-inbox/browser-test/project-preview.browser.e2e.ts"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "apps/web/src/features/tasks-view/project-discussion-opener.test.ts"
  - "apps/web/src/features/tasks-view/project-discussion-opener.ts"
  - "apps/web/src/features/tasks-view/route-views.tsx"
  - "apps/web/src/lib/core/orchestrator.tsx"
  - "docs/agent-guide/home.md"
  - "docs/agent-guide/notifications.md"
  - "postmortems/2026/2026-12-04-pr13576-land-on-the-comment-in-a-split-already-showing-the-item.md"
severity: user-facing
source: written
---

# fix(notifications): land on the comment in a split already showing the item

[#13576](https://github.com/macro-inc/macro/pull/13576), merged 2026-12-04.

## Symptom

Clicking a comment notification for a task, document or project that another split already showed brought that split forward with **Content already open** and left it where it was, far from the comment.

## Root cause

`createPreviewSelectionGuard`, shared by Notifications and Home, forwarded only a channel message to the view already holding the item; for a task, document or project it activated that split and dropped the target's location. A project open in Tasks registered no block handle, so nothing could reach it anyway.

## Fix

The guard sends the target's location to the holding view through its block handle (`goToLocationFromParams`), only when that view has one registered now (new synchronous `BlockOrchestrator.hasBlockHandle`), so views without a handle keep the warning instead of waiting five seconds. `ProjectDetailRouteView` registers an `initiative` handle that opens Overview at the message, or lands again on the message already shown. The Notifications view's project path uses the same forwarding.

## How it was found

A task in an app polish review, reproduced on dev and the PR preview at desktop width with the item open in a second split.

## Prevention

Unit tests in `createPreviewSelectionGuard.test.tsx` and `project-discussion-opener.test.ts`, and a Notifications browser test for a project held by another pane (`project-preview.browser.e2e.ts`).

## Prior art

- [#9053](https://github.com/macro-inc/macro/pull/9053) postmortems/2026/2026-10-28-pr9053-navigate-to-replies-in-open-channel-previews.md: the guard learned to forward a channel's target message to the open channel; this extends the same forwarding to documents and projects.
- [#6884](https://github.com/macro-inc/macro/pull/6884) postmortems/2026/2026-09-23-pr6884-navigate-an-open-document-when-a-comment-mention.md: comment navigation into an open document needs the view's registered block handle, which projects in Tasks lacked.
- [#12956](https://github.com/macro-inc/macro/pull/12956) postmortems/2026/2026-12-02-pr12956-keep-e-and-arrows-working-after-already-open.md: selection-following previews keep the list active (`keepActive`), so forwarding while the keyboard follows must not move focus.
