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
source: backfilled
---

# fix(recents): record opens of agent sessions, projects, CRM records and Drive folders

[#11332](https://github.com/macro-inc/macro/pull/11332), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Opening an item through `BlockLoader` records the view: the user-history upsert, which orders Recents, viewed sorts and Quick Access, plus the item's local `viewedAt`. On desktop, several items open in route-owned views that never reach that tracker:

- agent sessions opened from the Agents view;
- Tasks projects;
- CRM companies and contacts;
- the Drive folder route.

Those items never rise in Recents however often they are opened. Tasks projects had no history writer at all: Soup reads a project's viewed time from `UserHistory` rows with item type `initiative`, and the client never wrote one. #11282 fixed the same gap for documents.

## Fix

- **`createOpenTracker(blockName, item)`** (`core/internal/open-tracker.ts`) records each open of an item a route-owned view shows, through `trackOpen`.
  - `item` is the shown item's id once it has loaded, and undefined while nothing is shown. An item that fails to load or is unavailable records nothing.
  - An open is a loaded item appearing, or appearing again after another item or after nothing. So in Drive, leaving a folder and coming back records again, while search, filters and refetches do not.
  - Inside a block it does nothing. `BlockLoader` already records that open, or the block is an embed, which is not an open. This lets shared views use the tracker even where a block also renders them: `InitiativeBlock` renders the project detail on touch, and the CRM block adapters render the company and contact details.
- **Callers:**
  - the Agents view's session pane. On a narrow touch pane, which hands the session to the agent block once measured, it waits for the pane to settle; `BlockLoader` records that open instead;
  - the Tasks project detail;
  - the CRM company and contact details;
  - the Drive view's current folder, once the folder list has loaded and contains it.
  - Home's project preview renders the project detail outside a block, so previewing a project there now records an open. That matches the blocks a Home preview panel already records.
- **Initiative history.** The tracker now writes `initiative` history. The history endpoint already accepts that item type and checks project access. As with company, contact and agent blocks, the initiative block records when it mounts. An open of a project the user cannot access is rejected by that check, and no row is written.
- **Preview-panel note.** The `open_entity` note no longer says preview panels are excluded. Blocks a preview panel shows (Home, Agents, notifications) are non-nested and record like any split, which is the existing behaviour.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/component/session-read-hosts.test.tsx`
- `apps/web/src/features/crm/views/record-detail.test.tsx`
- `apps/web/src/lib/core/internal/open-tracker.test.ts`
- `apps/web/src/lib/core/internal/trackBlockOpened.test.ts`

## Prior art

_not recorded_
