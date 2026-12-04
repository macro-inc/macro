---
pr: 8052
title: "fix(slack): expose Pipedream OAuth connections in production"
date: 2026-10-14
area: "slack"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/connections/ConnectedView.tsx"
  - "apps/web/src/features/settings/connections/ConnectionsPage.test.tsx"
  - "apps/web/src/features/settings/connections/DiscoverView.tsx"
  - "apps/web/src/features/settings/connections/provider-meta.tsx"
  - "apps/web/src/features/slack-import/slack-import.test.tsx"
  - "apps/web/src/lib/core/component/AI/constant/mcpServers.ts"
  - "apps/web/src/lib/core/pipedream/catalog.ts"
  - "apps/web/src/lib/core/pipedream/slugs.test.ts"
  - "apps/web/src/lib/core/pipedream/slugs.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "docs/SLACK_LIVE_CHANNEL_IMPORT.md"
severity: user-facing
source: backfilled
---

# fix(slack): expose Pipedream OAuth connections in production

[#8052](https://github.com/macro-inc/macro/pull/8052), merged 2026-10-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Slack OAuth disappeared from production Connections because the Pipedream catalog inherited the native Slack integration’s development-only restriction. Remove that restriction from Pipedream discovery and show Slack among featured providers in production.

Use Pipedream’s documented `slack_v2` OAuth connector for new connections while retaining both aliases for existing accounts. Connecting through Settings grants access; channel discovery and import remain explicit user actions.

Validation:
- 44 focused connection, Slack import, and slug tests passed.
- Frontend TypeScript checking and `just check` passed.
- Chromium in production mode with fake backend/OAuth responses: Slack is visible, Connect uses `slack_v2`, authorization starts neither discovery nor import, and importing requires explicit discovery, channel selection, and submission.

Live Slack consent was not exercised. The native Slack integration’s development-only gate remains in place.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/connections/ConnectionsPage.test.tsx`
- `apps/web/src/features/slack-import/slack-import.test.tsx`
- `apps/web/src/lib/core/pipedream/slugs.test.ts`

## Prior art

_not recorded_
