---
pr: 1419
title: "fix(connector-import): show import providers only when the connectors catalog offers them"
date: 2026-12-13
area: "connector-import"
crates:
  - "web"
paths:
  - "apps/web/src/features/connector-import/connector-import-dialog.tsx"
  - "apps/web/src/features/connector-import/context/contracts.ts"
  - "apps/web/src/features/connector-import/core/catalog.ts"
  - "apps/web/src/features/connector-import/core/catalog.test.ts"
  - "apps/web/src/features/connector-import/views/import-dialog.tsx"
  - "postmortems/2026/2026-12-13-pr1419-show-import-providers-only-when-the-connectors-catalog-offers-them.md"
severity: user-facing
source: written
---

# fix(connector-import): show import providers only when the connectors catalog offers them

[#1419](https://github.com/macro-inc/macro-internal/pull/1419).

## Symptom

The Documents import dialog offered OneDrive with a Connect button, and
clicking it failed with a toast: "microsoft is not in the catalog".

## Root cause

#1122 set the Microsoft catalog rows to `deprecating`, which stops serving new
connections, so the connector service answers `UnknownApp`. The import
dialog's providers are a hardcoded list (`core/catalog.ts`) and its Connect
button never consulted the catalog, so any provider the catalog stops serving
keeps a Connect button that can only fail.

## Fix

The dialog filters its providers through `servedProviders`: a row shows when
the connectors catalog lists its app as available, or the user already holds
an importable connection to it. Until the catalog loads every row stays.

## How it was found

Code reading across #1122 and #1095.

## Prevention

`core/catalog.test.ts` covers a catalog without `microsoft` (no OneDrive row),
with it, with an importable connection, and before load.

## Prior art

- [#981](https://github.com/macro-inc/macro-internal/pull/981): Settings showed a Reconnect for an app the catalog no longer served; same lesson, gate actions on what the catalog serves.
