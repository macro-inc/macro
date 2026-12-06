---
pr: 9448
title: "fix(notifications): share immediate read behavior across opened items"
date: 2026-11-04
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/block-agent/mark-session-notifications-seen.ts"
  - "apps/web/src/features/block-chat/component/Block.tsx"
  - "apps/web/src/features/block-email/component/Block.tsx"
  - "apps/web/src/features/block-email/component/EmailThreadLoadGate.test.tsx"
  - "apps/web/src/features/block-email/component/EmailThreadLoadGate.tsx"
  - "apps/web/src/features/block-md/component/Block.tsx"
  - "apps/web/src/features/block-pr/views/PrDetail.test.ts"
  - "apps/web/src/features/block-pr/views/PrDetail.tsx"
  - "apps/web/src/features/calendar/mark-event-notifications-seen.ts"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/mark-record-notifications-seen.ts"
  - "apps/web/src/features/drive-view/drive-host-actions.ts"
  - "apps/web/src/features/drive-view/drive-view.tsx"
  - "apps/web/src/features/drive-view/views/MarkdownDetail.tsx"
  - "apps/web/src/features/email-thread/thread-read-adapter.ts"
  - "apps/web/src/features/email-view/components/EmailDetailView.tsx"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/email-view-context.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/notifications/components/NotificationReadMarker.tsx"
  - "apps/web/src/features/notifications/index.ts"
  - "apps/web/src/features/notifications/mark-row-seen.ts"
  - "apps/web/src/features/notifications/tests/agent-session-notification-read.test.ts"
  - "apps/web/src/features/notifications/tests/calendar-notification-read.test.ts"
  - "apps/web/src/features/notifications/tests/crm-notification-read.test.ts"
  - "apps/web/src/features/notifications/tests/debounced-notification-read-marker.test.tsx"
  - "apps/web/src/features/notifications/tests/row-notification-read.test.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.ts"
  - "apps/web/src/features/tasks-view/AGENTS.md"
  - "apps/web/src/features/tasks-view/components/task-list/TaskList.tsx"
  - "apps/web/src/features/tasks-view/tasks-board.test.tsx"
  - "apps/web/src/features/tasks-view/tasks-board.tsx"
  - "apps/web/src/features/tasks-view/tasks-gantt.tsx"
  - "apps/web/src/features/tasks-view/tasks-view-context.tsx"
  - "apps/web/src/lib/queries/email/read-state-graphql.test.tsx"
  - "apps/web/src/lib/queries/email/read-state.ts"
  - "apps/web/src/lib/queries/email/thread.ts"
  - "apps/web/src/lib/queries/notification/entity-mutations.ts"
  - "apps/web/src/lib/queries/notification/tests/entity-mutations.test.ts"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/notifications.md"
  - "docs/agent-guide/pull-requests.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(notifications): share immediate read behavior across opened items

[#9448](https://github.com/macro-inc/macro/pull/9448), merged 2026-11-04.

## Symptom

An unread dot could remain visible after opening an item until the detail view's read timer ran.

## Root cause

Row-open read handling was spread across entity-specific paths, and email required a separate mailbox-state update.

## Fix

A shared row-open handler updates notification state optimistically across supported entities and reuses email's mailbox read operation. Detail entry points mark eligible mounted items read, and GraphQL accepts initiative targets for projects.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/notifications/tests/row-notification-read.test.ts` and the related detail and read-marker tests cover immediate reads and mount behavior.

## Prior art

- [#8658](https://github.com/macro-inc/macro/pull/8658): Earlier immediate unread clearing for agent session rows.
