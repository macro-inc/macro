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
source: backfilled
---

# fix(crm): clear unread notifications when opening records

[#9377](https://github.com/macro-inc/macro/pull/9377), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Opening a company or contact from the Companies or People lists could leave its blue unread dot visible. The row renders attached notifications, but CRM relied on a visible-message reader backed by a separate, paginated global feed.

## Fix

- Mark CRM row notifications read on list activation, matching calendar events.
- Reuse the notification source's optimistic updates and failure rollback. With no loaded notifications, use an entity read for both companies and contacts; GraphQL avoids starting the global feed, and REST waits for its feed to load.
- Cover companies and contacts, attached arrays and accessors, stale rows, failures, retries, and loading legacy feeds; document the read behavior.

[Task](https://macro.com/app/task/01a19df0-09b9-758b-9f27-48a4e135b77c)

<details>
<summary>Before/after: isolated notification component fixture</summary>

The fixture uses the real notification source, unread indicator, and read handlers with a controlled transport and an empty global feed.

| | Before | After |
| --- | --- | --- |
| Desktop company |  |  |
| Phone contact |  |  |

</details>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/notifications/tests/crm-notification-read.test.ts`

## Prior art

_not recorded_
