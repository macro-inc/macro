---
pr: 11332
title: "fix(recents): record opens of agent sessions, projects, CRM records and Drive folders"
date: 2026-11-18
area: "recents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/AgentSessionPane.tsx"
  - "apps/web/src/features/block-agent/component/session-read-hosts.test.tsx"
  - "apps/web/src/features/crm/views/company-detail.tsx"
  - "apps/web/src/features/crm/views/contact-detail.tsx"
  - "apps/web/src/features/crm/views/record-detail.test.tsx"
  - "apps/web/src/features/drive-view/drive-view.tsx"
  - "apps/web/src/features/projects/project-detail.tsx"
  - "apps/web/src/lib/analytics/app-events.ts"
  - "apps/web/src/lib/core/internal/open-tracker.test.ts"
  - "apps/web/src/lib/core/internal/open-tracker.ts"
  - "apps/web/src/lib/core/internal/trackBlockOpened.test.ts"
  - "apps/web/src/lib/core/internal/trackBlockOpened.ts"
  - "apps/web/src/lib/service-clients/service-storage/itemType.ts"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: enriched
---

# fix(recents): record opens of agent sessions, projects, CRM records and Drive folders

[#11332](https://github.com/macro-inc/macro/pull/11332), merged 2026-11-18.

## Symptom

Agent sessions, projects, CRM records and Drive folders opened through app views could fail to move up in Recents.

## Root cause

These route-owned detail views bypassed `BlockLoader` and therefore its open tracker. Projects also lacked a history writer for the initiative item type.

## Fix

Mount `createOpenTracker` in the route-owned detail views and record successfully loaded item identities through `trackOpen`. Write initiative history for project views and avoid double tracking when touch hands off to a block.

## How it was found

_not recorded_

## Prevention

Add tracker coverage in `lib/core/internal/open-tracker.test.ts` and `trackBlockOpened.test.ts`, and host cases in `session-read-hosts.test.tsx` and `record-detail.test.tsx`.

## Prior art

- [#11282](https://github.com/macro-inc/macro/pull/11282): Earlier fix for documents bypassing tracking on a route-owned open.
