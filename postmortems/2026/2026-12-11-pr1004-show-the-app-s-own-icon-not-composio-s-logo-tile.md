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
severity: user-facing
source: written
---

# fix(composio): show the app's own icon, not Composio's logo tile

[#1004](https://github.com/macro-inc/macro-internal/pull/1004).

## Symptom

Meta Ads, served through Composio, showed a Composio wordmark tile as its
icon instead of Meta's icon.

## Root cause

A Composio app's icon came only from the toolkit's logo that Composio
reports (`icons::vendor_or_monogram(config.logo, ..)` in
`source_composio/src/apps.rs`), and Composio lists Meta Ads with a logo tile
of its own. The shipped metadata for `meta_ads` also pointed at that same
Composio logo URL.

## Fix

Composio apps now take the icon Macro ships for the app first (when it
parses as an icon), then the toolkit's logo, then a monogram. Meta Ads'
shipped icon is now Meta's GitHub organization avatar. The migrated-catalog
test also counts the slackbot catalog migration, which had made it fail on
main.

## How it was found

Seen in the integrations list; the icon URL traced back to Composio's
toolkit logo.

## Prevention

A unit test that a shipped icon wins over the toolkit's logo, and the
Composio runbook says where an app's icon comes from.

## Prior art

None found.
