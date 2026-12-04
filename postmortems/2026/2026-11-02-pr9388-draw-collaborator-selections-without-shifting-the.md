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
source: enriched
---

# fix(databases): draw collaborator selections without shifting the grid

[#9388](https://github.com/macro-inc/macro/pull/9388), merged 2026-11-02.

## Symptom

Remote database selections moved rows and covered cell values. A view-only collaborator could also appear to be editing.

## Root cause

Selection used borders on the cell box, and presence did not distinguish verified edit and view states.

## Fix

Draw selection without changing cell dimensions and move the collaborator name outside the value. Carry view/edit status in awareness and prevent view-only editors from reporting edit presence.

## How it was found

_not recorded_

## Prevention

Added database-grid browser verification to main CI and updated `database-table.test.tsx` and `databases/src/domain/service/test/awareness.rs`.

## Prior art

None found.
