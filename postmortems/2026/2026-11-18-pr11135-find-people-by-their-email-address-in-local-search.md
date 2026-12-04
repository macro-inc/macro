---
pr: 11135
title: "fix(contacts): find people by their email address in local search"
date: 2026-11-18
area: "contacts"
crates:
  - "cache-core"
  - "cache-turso"
  - "client"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "crates/client/README.md"
  - "crates/client/cache-core/AGENTS.md"
  - "crates/client/cache-core/src/people/name_search.rs"
  - "crates/client/cache-core/src/people/name_search/reader.rs"
  - "crates/client/cache-turso/AGENTS.md"
  - "crates/client/cache-turso/src/storage/name_search.rs"
  - "crates/client/cache-turso/src/storage/name_search/sql.rs"
  - "crates/client/cache-turso/src/storage/name_search/test.rs"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/search.md"
  - "docs/design/contact-name-search-proposal.md"
  - "docs/design/disk-backed-contacts.md"
severity: user-facing
source: enriched
---

# fix(contacts): find people by their email address in local search

[#11135](https://github.com/macro-inc/macro/pull/11135), merged 2026-11-18.

## Symptom

Local recipient search could miss people entered by domain or address local part even though server fallback found them.

## Root cause

The name-first cache path matched queries without an at-sign only against display names.

## Fix

The local people search adds a final address-term stage after the name tiers. It uses the lowercase address fact while retaining the earlier name ordering.

## How it was found

_not recorded_

## Prevention

`crates/client/cache-turso/src/storage/name_search/test.rs` covers local people search ordering and address matches.

## Prior art

- [#9994](https://github.com/macro-inc/macro/pull/9994): Introduced the name-first local matching path.
