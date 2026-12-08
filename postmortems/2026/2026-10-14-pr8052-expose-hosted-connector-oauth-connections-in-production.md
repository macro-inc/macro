---
pr: 8052
title: "fix(slack): expose hosted connector OAuth connections in production"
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
  - "docs/AGENT_GUIDE/surfaces.md"
  - "docs/SLACK_LIVE_CHANNEL_IMPORT.md"
severity: user-facing
source: "written"
---

# fix(slack): expose hosted connector OAuth connections in production

Historical record: the hosted connector provider discussed here has since been
removed. The linked PR preserves the original source paths and implementation.

[#8052](https://github.com/macro-inc/macro/pull/8052), merged 2026-10-14.

## Symptom

Slack OAuth was missing from the production Connections discovery list.

## Root cause

The hosted connector catalog reused the environment filter for the separate native Slack integration, which was development-only.

## Fix

The Connections views use the featured provider list without the native restriction. New hosted connector connections use `slack_v2` and existing accounts still resolve through either alias.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/settings/connections/ConnectionsPage.test.tsx`, `apps/web/src/features/slack-import/slack-import.test.tsx`, and the retired connector’s `slugs.test.ts` cover discovery, import, and slug behavior.

## Prior art

None found.
