---
pr: 9388
title: "fix(databases): draw collaborator selections without shifting the grid"
date: 2026-11-02
area: "databases"
crates:
  - "database_webhooks"
  - "databases"
  - "sdk"
  - "sdk-docs"
  - "web"
paths:
  - ".github/workflows/web-app-check-main.yml"
  - "apps/web/AGENTS.md"
  - "apps/web/justfile"
  - "apps/web/src/features/database/browser-test/grid.html"
  - "apps/web/src/features/database/browser-test/grid.tsx"
  - "apps/web/src/features/database/browser-test/playwright.config.ts"
  - "apps/web/src/features/database/browser-test/presence.browser.e2e.ts"
  - "apps/web/src/features/database/browser-test/vite.config.ts"
  - "apps/web/src/features/database/components/database-table.test.tsx"
  - "apps/web/src/features/database/components/database-table.tsx"
  - "apps/web/src/lib/queries/storage/databases-sync.test.ts"
  - "apps/web/src/lib/queries/storage/databases-sync.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/awarenessRelay.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/database_webhooks/src/wiring/test.rs"
  - "crates/databases/src/domain/ports.rs"
  - "crates/databases/src/domain/service.rs"
  - "crates/databases/src/domain/service/test/awareness.rs"
  - "crates/databases/src/domain/service/test/fakes.rs"
  - "crates/databases/src/outbound/gateway_event_publisher.rs"
  - "crates/databases/src/outbound/gateway_event_publisher/test.rs"
  - "docs/agent-guide/databases.md"
  - "packages/sdk-docs/reference/generated/storage/types.gen/type-aliases/AwarenessRelay.md"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/web_app_check_main.rs"
severity: user-facing
source: backfilled
---

# fix(databases): draw collaborator selections without shifting the grid

[#9388](https://github.com/macro-inc/macro/pull/9388), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

When someone else was in a database, their selected cell was outlined with
borders on the cell itself, so the row grew 4px whenever presence appeared and
shifted again each time they moved. Their name sat inside the cell's top-left
corner, covering its value. Nothing told an editor that a collaborator could
only view, and a view-only client could report itself as editing.

Macro tasks:
- MACRO-4558

## Fix

```
before                         after
┌──────────────┐               ┌──────────────┐ [Alex]   name above the
│[Alex]value   │ +4px row      │ value        │          top-right corner
└──────────────┘               └──────────────┘
 border on the cell             overlay span, position: absolute
```

The outline is an absolutely positioned overlay inside the cell, so it never
takes layout space. Labels sit above the selection's top-right corner, outside
the cell. A row carrying labels drops `content-visibility: auto`, because its
paint containment clips anything outside the row. An IntersectionObserver on a
1px edge at the cell's top decides whether labels paint over the sticky header
and summary (cell edge in view) or slide under them (cell scrolled away).

The server stamps `canEdit` on each awareness relay from the caller's grant,
and never relays a view-only caller as editing.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/database/browser-test/grid.html`
- `apps/web/src/features/database/browser-test/grid.tsx`
- `apps/web/src/features/database/browser-test/playwright.config.ts`
- `apps/web/src/features/database/browser-test/presence.browser.e2e.ts`
- `apps/web/src/features/database/browser-test/vite.config.ts`
- `apps/web/src/features/database/components/database-table.test.tsx`
- `apps/web/src/lib/queries/storage/databases-sync.test.ts`

## Prior art

_not recorded_
