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
source: backfilled
---

# fix(contacts): find people by their email address in local search

[#11135](https://github.com/macro-inc/macro/pull/11135), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Since the local people search moved to name-first matching (#9994), a query without an `@` was compared with the display name only. Recipient pickers and the other personal suggestion menus therefore found nothing for:

- a domain (`gmail.com`, `example.com`)
- a local part that differs from the name (`jdoe` for Jane Doe `<jdoe1@example.org>`)

Contacts with no name still matched, because their local part stands in as the name. The server fallback has always matched addresses, so the same query gave different results depending on whether the tab had a local cache.

## Fix

Name queries get one more stage, after the three name stages. A contact matches it when every query term occurs in their lowercase address.

```
exact name  >  word prefix  >  name contains  >  address terms   (each recent-first)
```

The stage reads the `email_lower` fact, which the people projection already derives for every contact. It uses the same bounded probe, ordered read and LIKE escaping as name contains. It runs only when the name stages leave room in the window. Queries containing `@`, and identity queries, keep their existing paths.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
