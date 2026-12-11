---
pr: 752
title: "fix(integrations): report built-in directory apps as Macro, not custom"
date: 2026-12-10
area: "integrations"
crates:
  - "connectors_core"
  - "connectors_outbound"
  - "connectors_inbound"
  - "web"
paths:
  - "crates/integrations/connectors/core/src/ports.rs"
  - "crates/integrations/connectors/core/src/resolve.rs"
  - "crates/integrations/connectors/core/src/service.rs"
  - "crates/integrations/connectors/outbound/src/app_directory/native.rs"
  - "apps/web/src/features/settings/connections/connection-source.tsx"
severity: user-facing
source: written
---

# fix(integrations): report built-in directory apps as Macro, not custom

[#752](https://github.com/macro-inc/macro-internal/pull/752).

## Symptom

In Settings → Integrations, apps from Macro's built-in directory (Linear,
Notion, and others) showed provider "Custom" and "You added this server
yourself", though the user never added them.

## Root cause

`SourceKind::Native` mapped to `Provider::Custom` for both kinds of native
row: a vendor's server from Macro's built-in directory (an overlay) and a
server the user added by URL. The shipped native catalog also defaulted to
`Custom`. #735 then made the web guess between them from the row's address,
adding a "Direct" label.

## Fix

The server decides: a native row that is an overlaid app, a native row at an
overlay's address (listed as a server with `connect-v2` on), and catalog
entries from the built-in directory report `macro`; only a server added by URL
reports `custom`. The web's guessing, "Direct" label and "Connects directly"
notice are removed; it renders the source the server sends.

## How it was found

User-facing report of the wrong label in production, then code reading of the
provider mapping.

## Prevention

Service tests pin the provider with the flag off and on (directory app →
`macro`, URL server → `custom`), plus the catalog, native directory and inbound
list endpoint tests; the web test checks `macro` rows get no notice.

## Prior art

- [#735](https://github.com/macro-inc/macro-internal/pull/735): patched the
  web to guess; superseded here.
- [#453](https://github.com/macro-inc/macro-internal/pull/453): introduced the
  provider field and the `Native => Custom` mapping.
