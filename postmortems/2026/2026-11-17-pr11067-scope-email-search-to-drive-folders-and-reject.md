---
pr: 11067
title: "fix(search): scope email search to Drive folders and reject CRM filters"
date: 2026-11-17
area: "search"
crates:
  - "entity_access"
  - "item_filters"
  - "sdk"
  - "search_service"
  - "web"
paths:
  - ".sqlx/query-88c099e6460c3ef3661cd198197cdfd7837034ec8304182f3d31afb958fdcbd0.json"
  - ".sqlx/query-ef4f197edf8554d80a138476eff3f62f97fd8eaec98e06d375886ef531448e90.json"
  - "apps/web/src/lib/service-clients/service-search/generated/models/emailFilters.ts"
  - "apps/web/src/lib/service-clients/service-search/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/emailFilters.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/entity_access/src/outbound.rs"
  - "crates/entity_access/src/outbound/pg_access_repo.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/email_thread_shares.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/email_thread_shares/test.rs"
  - "crates/item_filters/src/lib.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/simple.rs"
  - "crates/search_service/src/api/search/simple/filter.rs"
  - "crates/search_service/src/api/search/simple/filter/test.rs"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/domain/email_search.rs"
  - "crates/search_service/src/domain/email_search/test.rs"
  - "crates/search_service/src/outbound/email_search.rs"
  - "packages/sdk/generated/search/types.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/search.json"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: backfilled
---

# fix(search): scope email search to Drive folders and reject CRM filters

[#11067](https://github.com/macro-inc/macro/pull/11067), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

After the Email view's filters moved into email search, three email filters
were still silently ignored by the search service:

- `project_ids` (Drive folders). A search scoped to a folder matched every
  thread in the caller's mailboxes. Drive's folder search sends it and trusts
  the server's folder scoping for email rows, so it would list unrelated mail.
  Drive currently hides search inside a folder, so today this reaches search
  through the public API and the SDK.
- `crm_domains` and `crm_addresses`. These widen the email list to the team's
  mailboxes under per-mailbox CRM consent. No first-party caller sends them to
  search, but the public API and the SDK accept them, and search ran without
  them.

## Fix

`project_ids` becomes a Postgres allowlist with the Email list's Project
candidate rule, the same rule the Drive folder list uses:

```
threads with project_id in the requested folders, where
  own inbox            -> included (left out under shared: only)
  folder granted to    -> included, whoever's inbox holds it
    one of my sources
  thread granted to    -> included (shared: include / only)
    one of my sources
```

A search takes at most 50 folders, and each folder's read stops at the
10,000-thread cap. The allowlist holds at most 10,000 threads; the other thread-level filters
(read, done, calendar, Sent, Drafts, attachments) are then checked per page of
hits, since a folder's threads can sit in other people's inboxes. Enrichment
now also reads a hit through a grant on its folder, so a teammate's thread in
a shared folder shows its subject and snippet. Without the grant, or once it
is revoked, neither the hit nor its content comes back.

`crm_domains` and `crm_addresses` are rejected with a 400 naming the field.
Supporting them in search would mean the list's CRM team scope and consent
checks, a feature with no caller.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
