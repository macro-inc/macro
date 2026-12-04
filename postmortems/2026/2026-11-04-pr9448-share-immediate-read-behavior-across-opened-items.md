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
source: backfilled
---

# fix(notifications): share immediate read behavior across opened items

[#9448](https://github.com/macro-inc/macro/pull/9448), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Opening an item could leave its unread dot visible until a detail timer ran. Separate row handlers covered only some entity types, and email also needed its mailbox cache updated.

## Fix

- Share optimistic row-open reads across documents/tasks, legacy chats, email, calendar events, agents, CRM records, PRs, calls, and projects. Use the same handler for Home previews, list activation, keyboard following, action advance, and split opens.
- Reuse the email read operation for row opens and detail controls, preserving inbox targeting and normalized-cache behavior. Refresh only the affected REST thread after a failed write, and preserve isolated Spam/Trash preview refreshes.
- Mark ready document/chat/PR/email details read on mount. Wait for cold REST notifications and cancel the read if the detail closes; keep email mailbox writes independent.
- Preserve channel and external-conversation message visibility rules and existing notification rollback.
- Support modern projects in entity-wide GraphQL notification writes with the `INITIATIVE` target; keep legacy Drive folders on `PROJECT`.

[Agent session](https://macro.com/app/agent/d85644cf-e88c-534b-a05f-54225f35211a)

<details>
<summary>Browser evidence: unread dot clears while the write is pending</summary>

Isolated Chromium fixture using the production row-read helper, notification source, and unread indicator with synthetic data and controlled network/cache boundaries.

| Before opening | Read update pending |
| --- | --- |
|  |  |

[Browser evidence](https://gab-dev.tail90e751.ts.net/pr-unread-dot/)

</details>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-email/component/EmailThreadLoadGate.test.tsx`
- `apps/web/src/features/block-pr/views/PrDetail.test.ts`
- `apps/web/src/features/email-view/email-view-context.test.tsx`
- `apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts`
- `apps/web/src/features/notifications/tests/agent-session-notification-read.test.ts`
- `apps/web/src/features/notifications/tests/calendar-notification-read.test.ts`
- `apps/web/src/features/notifications/tests/crm-notification-read.test.ts`
- `apps/web/src/features/notifications/tests/debounced-notification-read-marker.test.tsx`
- `apps/web/src/features/notifications/tests/row-notification-read.test.ts`
- `apps/web/src/features/tasks-view/tasks-board.test.tsx`
- `apps/web/src/lib/queries/email/read-state-graphql.test.tsx`
- `apps/web/src/lib/queries/notification/tests/entity-mutations.test.ts`

## Prior art

_not recorded_
