---
pr: 945
title: "fix(connectors): leave out catalog sources a process has no handler for"
date: 2026-12-11
area: "connectors"
crates:
  - "integration_catalog"
paths:
  - "crates/integrations/integration_catalog/AGENTS.md"
  - "crates/integrations/integration_catalog/src/composition.rs"
  - "crates/integrations/integration_catalog/src/composition/test.rs"
  - "crates/integrations/integration_catalog/src/store.rs"
  - "crates/integrations/integration_catalog/src/store/test.rs"
  - "docs/runbooks/connector-catalog.md"
severity: user-facing
source: written
---

# fix(connectors): leave out catalog sources a process has no handler for

[#945](https://github.com/macro-inc/macro-internal/pull/945).

## Symptom

`GET /internal/connectors/catalog` answered 500 on every stack without
Doppler, so local stacks and the full-stack CI tier failed at "Setting up the
connector catalog". A production harness without a Nango key would have
failed every catalog read the same way.

## Root cause

The catalog seed migration inserts a `sources` row for every source, but
`compose` registers Nango, Composio and the connector only when their
credentials are set. `KnownSources::parse` in `store.rs` failed the whole
read for any stored source id the process had not registered.

## Fix

The store leaves out a source this process has no handler for, with its
`integrations` rows, and logs each such id once per process;
`Composed::start()` reads the catalog once so the log shows at deploy.

## How it was found

The scheduled full-stack CI run on main failed at the catalog setup step;
code reading traced it to the store's source parse.

## Prevention

Store tests read the full seed with Composio unregistered and with only the
always-built sources; a composition test composes with no hosted source over
the full seed and reads the catalog route's table and the catalog search.
The composition tests no longer delete the hosted sources' seed rows first,
which had hidden the bug.

## Prior art

- #222: listed Macro's own apps when the connector's catalog can't be read (a
  failed catalog read, handled at the listing rather than the store).
