---
pr: 8507
title: "fix(settings): restore glass cards and compact integrations"
date: 2026-10-22
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/settings/Email.tsx"
  - "apps/web/src/features/settings/GitHub.tsx"
  - "apps/web/src/features/settings/Granola.tsx"
  - "apps/web/src/features/settings/Integrations.tsx"
  - "apps/web/src/features/settings/IntegrationsPage.tsx"
  - "apps/web/src/features/settings/connections/ConnectedView.tsx"
  - "apps/web/src/features/settings/connections/DiscoverView.tsx"
  - "apps/web/src/features/settings/connections/add-custom-mcp-dialog.tsx"
  - "apps/web/src/features/settings/connections/integrations-view.test.tsx"
  - "apps/web/src/features/settings/connections/integrations-view.tsx"
  - "apps/web/src/features/settings/primitives.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(settings): restore glass cards and compact integrations

[#8507](https://github.com/macro-inc/macro/pull/8507), merged 2026-10-22.

## Symptom

Settings cards lost their raised appearance, and Integrations was wider and more vertically spaced than other settings views.

## Root cause

The settings cleanup switched cards to flat surfaces and gave Integrations a separate width.

## Fix

Restore the shared composer surface and standard settings width in Integrations. Compact the account controls and use even padding in both Add MCP Server dialog headers.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
