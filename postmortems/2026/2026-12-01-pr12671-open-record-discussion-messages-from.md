---
pr: 12671
title: "fix(crm): open record Discussion messages from Notifications and splits"
date: 2026-12-01
area: "crm"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.test.tsx"
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.tsx"
  - "apps/web/src/features/block-contact/component/ContactBlockAdapter.test.tsx"
  - "apps/web/src/features/block-contact/component/ContactBlockAdapter.tsx"
  - "apps/web/src/features/crm/crm-record-block.ts"
  - "apps/web/src/features/crm/route-adapter.test.tsx"
  - "apps/web/src/features/crm/route-adapter.ts"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/notifications-inbox/primitives/notification-location.test.ts"
  - "apps/web/src/features/notifications-inbox/primitives/notification-location.ts"
  - "apps/web/src/features/notifications-inbox/views/inbox-preview-target.test.ts"
  - "apps/web/src/features/notifications-inbox/views/inbox-preview-target.ts"
  - "apps/web/src/features/notifications/crm-discussion-notification.test.ts"
  - "apps/web/src/features/notifications/crm-discussion-notification.ts"
  - "apps/web/src/features/notifications/index.ts"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: backfilled
---

# fix(crm): open record Discussion messages from Notifications and splits

[#12671](https://github.com/macro-inc/macro/pull/12671), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

A message open that names a company's or contact's Discussion message could land without it:

- **Notifications rows on touch.** A tap on a person's or company's Discussion-mention row opened the record at the top. Touch Notifications opens a row through the shared list open (`openEntityInSplitFromUnifiedList`), which gives documents and channels their comment or message but gave CRM records nothing. The desktop preview already opened at the message.
- **Desktop shift-click.** The same open runs for a shift-click on the row, so a split already showing the record was handed the list tab and no message.
- **A record on another tab.** A message request that reached a record shown on Emails, Tasks or any tab other than Overview (another split showing it, or a phone's record page already open) stayed on that tab. Only Overview holds the Discussion, so the message never showed.

## Fix

- **Rows:** `getCrmDiscussionMessage` (next to `getDocumentCommentNotification`) reads the message of a row's newest outstanding notification when it is a Discussion one. `openEntity` opens such a row at it. On desktop it opens the Customers record route with the message as the open's `search`, which sends the open through the router, whose claim on the record hands it to a split already showing the record. (As Customers content alone, the split manager matches it by its shell and reuses any split showing Customers.) On touch it opens the record page with the message as a param, and sends it through `goToLocationFromParams` when the page was already open, as documents do. The desktop Notifications preview picks a row's message with the same helper; one notification chosen from a stack opens at its own message (`crmDiscussionMessageId`), done or not, as it did before.
- **Customers:** the route adapter answers a new message request on a record shown on another tab by replacing the entry with Overview, keeping the request, so Back returns to the tab.
- **Record pages:** `followRecordCommentLink` takes a way to show Overview and returns the opener the page's `goToLocationFromParams` uses (`recordLocationOpener`), so a link or an in-place open that asks for a message once the page is open brings Overview back. The request present when the page mounts sets only the message, so a page restored by Back keeps its section.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-company/component/CompanyBlockAdapter.test.tsx`
- `apps/web/src/features/block-contact/component/ContactBlockAdapter.test.tsx`
- `apps/web/src/features/crm/route-adapter.test.tsx`
- `apps/web/src/features/next-soup/utils.test.ts`
- `apps/web/src/features/notifications-inbox/primitives/notification-location.test.ts`
- `apps/web/src/features/notifications-inbox/views/inbox-preview-target.test.ts`
- `apps/web/src/features/notifications/crm-discussion-notification.test.ts`

## Prior art

_not recorded_
