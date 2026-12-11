---
pr: 1004
title: "fix(composio): show the app's own icon, not Composio's logo tile"
date: 2026-12-11
area: "composio"
crates:
  - "source_composio"
  - "integrations_outbound"
  - "integration_catalog"
paths:
  - "crates/integrations/integration_catalog/src/store/test.rs"
  - "crates/integrations/integrations/outbound/src/app_metadata/native_apps.json"
  - "crates/integrations/sources/source_composio/src/apps.rs"
  - "crates/integrations/sources/source_composio/src/apps/test.rs"
  - "crates/integrations/sources/source_composio/src/models.rs"
  - "crates/integrations/sources/source_composio/src/source/test.rs"
  - "docs/runbooks/composio.md"
  - "postmortems/2026/2026-12-11-pr1004-show-the-app-s-own-icon-not-composio-s-logo-tile.md"
  - "postmortems/2026/2026-12-11-pr1004-show-the-apps-own-icon-not-composios-logo-tile.md"
severity: user-facing
source: written
---

# fix(composio): show the app's own icon, not Composio's logo tile

[#1004](https://github.com/macro-inc/macro-internal/pull/1004).

## Symptom

Once Composio served Meta Ads on dev (#980), the connector catalog showed it with a white tile reading "Meta" in plain text instead of Meta's logo.

## Root cause

Composio's apps took their icon only from the toolkit logo Composio lists (`logos.composio.dev/api/<toolkit>`). For some toolkits, Meta Ads among them, that is a wordmark tile Composio draws rather than the vendor's mark, and the icon Macro ships for the app was never consulted.

## Fix

A Composio app's icon is the `icon_url` Macro ships for its app id (`native_apps.json`), then the toolkit's logo, then a monogram. Meta Ads ships Meta's icon (its GitHub organization avatar). The migrated-catalog store test also counts the slackbot catalog migration, which it had rejected since that landed.

## How it was found

Reviewing Meta Ads in the dev catalog after #980 deployed; fetching the logo URL showed Composio's own SVG with the text "Meta".

## Prevention

`the_shipped_icon_wins_over_composios_logo` and the Meta Ads test in `source_composio` assert the shipped icon wins and that Meta Ads' icon is not Composio's.

## Prior art

- #980 added Meta Ads through Composio with the toolkit logo as its icon.
- #981 touched the same Composio connect path (reconnects) the same day.
