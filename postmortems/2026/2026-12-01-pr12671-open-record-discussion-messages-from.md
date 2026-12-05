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
source: enriched
---

# fix(crm): open record Discussion messages from Notifications and splits

[#12671](https://github.com/macro-inc/macro/pull/12671), merged 2026-12-01.

## Symptom

Opening a CRM discussion notification by tapping or Shift-clicking could land at the top of a record or on a tab without its discussion.

## Root cause

The shared row opener did not pass a CRM discussion message target. Existing record views also did not consistently switch to Overview for message navigation.

## Fix

Extract the message from the outstanding discussion notification and route to the record with that target. Update company and contact adapters to open Overview and navigate to the discussion on an existing record.

## How it was found

_not recorded_

## Prevention

Add extraction and routing coverage in `crm-discussion-notification.test.ts`, `crm/route-adapter.test.tsx`, and company and contact adapter tests.

## Prior art

- [#12550](https://github.com/macro-inc/macro/pull/12550): Added record discussion scrolling for links that already carry a message target.
- [#12159](https://github.com/macro-inc/macro/pull/12159): Earlier fix to honor record tab links on phones.
