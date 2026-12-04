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
source: backfilled
---

# fix(settings): restore glass cards and compact integrations

[#8507](https://github.com/macro-inc/macro/pull/8507), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

The settings cleanup replaced raised composer cards with flat surfaces and gave Integrations a wider layout than the other settings pages. Core integration cards also took up unnecessary vertical space, while Add MCP Server had less padding above its title than on its sides.

## Fix

- Restore the shared composer surface across settings cards, installed connectors, featured/catalog apps, empty states, and setup rows: glass in dark mode, soft shadows in light mode, and the existing touch treatment.
- Use the standard settings content width for Integrations.
- Stack core integrations in one column, combine GitHub and Granola account controls into compact rows, and place email account details inline with wrapping on narrow screens.
- Give both Add MCP Server dialog headers equal 24px padding and allow integration actions to wrap on phones.
- Give catalog search and category filtering matching labelled 44px outlined controls, using the shared input group and clear action; stack them on narrow panels.
- Update the settings guide and web agent guidance.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/connections/integrations-view.test.tsx`

## Prior art

_not recorded_
