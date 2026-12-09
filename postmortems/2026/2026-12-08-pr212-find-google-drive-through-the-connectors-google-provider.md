---
pr: 212
title: "fix(import-drive): find Google Drive through the connector's google provider on connect-v2"
date: 2026-12-08
area: "import-drive"
crates:
  - "connectors_core"
  - "connectors_outbound"
  - "import_drive_outbound"
paths:
  - "crates/importers/import_drive/AGENTS.md"
  - "crates/importers/import_drive/outbound/src/client.rs"
  - "crates/importers/import_drive/outbound/src/client/test.rs"
  - "crates/integrations/connectors/core/src/catalog.rs"
  - "crates/integrations/connectors/core/src/catalog/test.rs"
  - "crates/integrations/connectors/core/src/ports.rs"
  - "crates/integrations/connectors/core/src/resolve.rs"
  - "crates/integrations/connectors/core/src/resolve/test.rs"
  - "crates/integrations/connectors/core/src/resolve/test/connect_v2.rs"
  - "crates/integrations/connectors/core/src/service.rs"
  - "crates/integrations/connectors/outbound/src/connector/source.rs"
  - "crates/integrations/connectors/outbound/src/connector/source/test.rs"
  - "crates/integrations/connectors/outbound/src/fake.rs"
  - "crates/integrations/connectors/outbound/src/fake/service_test.rs"
  - "crates/integrations/connectors/outbound/src/fake/service_test/connect_v2.rs"
  - "crates/integrations/connectors/outbound/src/fake/source.rs"
severity: user-facing
source: written
---

# fix(import-drive): find Google Drive through the connector's google provider on connect-v2

[#212](https://github.com/macro-inc/macro-internal/pull/212).

## Symptom

With the `connect-v2` flag on, the Google Drive import reported Google Drive
as not connected even for a user whose Google connection through the
connector covers Drive.

## Root cause

The importer asks the connectors service for API access to the app
`google_drive`. On the flag an app is a connector provider id, and the
connector serves Drive, Docs and Sheets as MCP servers of one provider,
`google`; no provider is named `google_drive`, so `counted_source` found no
source and the lookup returned no handle.

## Fix

Rule 10 in `connectors_core::resolve`: with the flag on, API access to an app
`<provider>_<server>` that the connector's `/providers` catalog lists as one
of a provider's MCP servers comes from that provider's connection. The
catalog is asked only when the user has no access to the app itself, and
never with the flag off. The same rule makes a background sync's `holders`
for the product include the provider's holders, and routes a connect or
reconnect to the product to the provider, where a held grant is stepped up
to the scopes the product was refused.

## How it was found

Code reading of the importer's lookup against the connector's catalog shape.

## Prevention

Rule tests for both flag states, service tests over the fakes, a
`ConnectorSource::provider_of` test against a mocked `/providers`, and Drive
importer tests that list and download through the connector's `google`
connection on the flag.

## Prior art

[#8042](https://github.com/macro-inc/macro/pull/8042) unified native and
Pipedream connectors into the same resolution; it predates the connector.
