---
pr: 13355
title: "fix(crm): land on a still-shared pipeline when access is revoked with Customers open"
date: 2026-12-04
area: "crm"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/features/block-database/primitives/view-selection.ts"
  - "apps/web/src/features/crm/browser-test/member-access/member-access.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/member-access/workspace-adapters.tsx"
  - "apps/web/src/features/crm/browser-test/pipelines.tsx"
  - "apps/web/src/features/crm/context/pipelines.ts"
  - "apps/web/src/features/crm/primitives/last-pipeline.test.ts"
  - "apps/web/src/features/crm/primitives/last-pipeline.ts"
  - "apps/web/src/features/crm/primitives/shared-pipelines.test.ts"
  - "apps/web/src/features/crm/primitives/shared-pipelines.ts"
  - "apps/web/src/features/crm/queries/pipeline-sharing.ts"
  - "apps/web/src/features/crm/queries/pipeline-write-refresh.test.tsx"
  - "apps/web/src/features/crm/queries/pipelines.ts"
  - "apps/web/src/lib/core/util/userScopedStorage.ts"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-04-pr13355-land-on-a-still-shared-pipeline-when-access-is-revoked.md"
severity: user-facing
source: written
---

# fix(crm): land on a still-shared pipeline when access is revoked with Customers open

[#13355](https://github.com/macro-inc/macro/pull/13355), merged 2026-12-04.

## Symptom

A member who lost CRM access while Customers was open landed on, and remembered, a team pipeline that was no longer shared with them, and saw "This pipeline is unavailable". A remembered pipeline they could no longer open stayed remembered.

## Root cause

Customers chose where to land from whatever pipeline list the cache held when access turned denied, which was the list read with CRM access. Waiting for a refresh to settle didn't help: the access change cancels queries (restoring their old data), then clears and refetches them, and a failed read also keeps the old data. Local writes stamped the list with a new update time, so an old list could also look newly read.

## Fix

`PipelinesSource.readAt` reports when the server last returned the list. `primitives/shared-pipelines.ts` records it at the revoke, asks for a read, and lands, remembers and shows the skeleton only once a list with a different read time arrives; a failed read shows the access-denied screen. Local writes go through `patchPipelineList`, which keeps the read time, and a list the server hasn't returned has none. A remembered pipeline is forgotten once a list read after the revoke lacks it (the route's own pipeline only after a read that follows its lookup).

## How it was found

Dev verification of member access to shared pipelines: revoking a member's CRM access with Customers open.

## Prevention

`shared-pipelines.test.ts` cases for a list that changes between the revoke and the read, a failed re-read, forgetting and keeping the remembered pipeline; `pipeline-write-refresh.test.tsx` cases that local writes keep the read time and a create into an unread list sets none; the member-access browser test revokes access with team pipelines in the cached list. Each fails without its guard.

## Prior art

- [#13180](https://github.com/macro-inc/macro/pull/13180) (feat, no postmortem): added landing members without CRM access on a pipeline shared with them, choosing from the cached list without checking when it was read.
