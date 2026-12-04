---
pr: 9377
title: "fix(crm): clear unread notifications when opening records"
date: 2026-11-02
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/mark-record-notifications-seen.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/notifications/tests/crm-notification-read.test.ts"
  - "apps/web/src/lib/queries/notification/entity-mutations.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): clear unread notifications when opening records

[#9377](https://github.com/macro-inc/macro/pull/9377), merged 2026-11-02.

## Symptom

Opening a company or contact could leave its blue unread dot visible.

## Root cause

CRM opened records through a reader backed by a separate paginated feed, while the list row already had attached notifications.

## Fix

Call `markRowNotificationsSeenOnOpen` on CRM row activation for immediate updates and rollback. When notifications are absent, use entity-level marking, waiting for feed readiness on REST.

## How it was found

_not recorded_

## Prevention

Cover both record types and rollback in `apps/web/src/features/notifications/tests/crm-notification-read.test.ts`.

## Prior art

None found.
