---
pr: 11065
title: "fix(search): apply Sent, Drafts and attachment filters in email search"
date: 2026-11-17
area: "search"
crates:
  - "email_db_client"
  - "item_filters"
  - "sdk"
  - "search_service"
  - "web"
paths:
  - ".sqlx/query-5177ff3be7424ca0bebe20755edb0ef679e07c5b780ac401511f394dcb2ae035.json"
  - ".sqlx/query-a32495309092d559a4a547ee96a04752a276e2e2ef026b74c81708f0f6ad5091.json"
  - ".sqlx/query-c7ba3cc8ea3fb82aa7f7d3a2a4c9c9fbf5a41edb8dfbc42a54a33eaf04fc4ff7.json"
  - ".sqlx/query-d53ffaf66a4eeaf0ba20a0f651cdfe6024107e82d4a78f563eeb5ebb0ee5e3b9.json"
  - "apps/web/src/features/email-view/queries/email-query.test.ts"
  - "apps/web/src/features/email-view/queries/email-search.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.test.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/attachmentKind.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/emailFilters.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/emailFiltersView.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/emailSearchView.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/index.ts"
  - "apps/web/src/lib/service-clients/service-search/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/attachmentKind.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/emailFilters.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/emailFiltersView.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/emailSearchView.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/email_db_client/AGENTS.md"
  - "crates/email_db_client/src/threads/search_filters.rs"
  - "crates/email_db_client/src/threads/search_filters/test.rs"
  - "crates/email_db_client/src/threads/update.rs"
  - "crates/item_filters/src/ast.rs"
  - "crates/item_filters/src/ast/email.rs"
  - "crates/item_filters/src/ast/tests.rs"
  - "crates/item_filters/src/lib.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "crates/search_service/src/domain/email_search.rs"
  - "crates/search_service/src/domain/email_search/test.rs"
  - "crates/search_service/src/outbound/email_search.rs"
  - "docs/agent-guide/email.md"
  - "packages/sdk/generated/search/index.ts"
  - "packages/sdk/generated/search/types.gen.ts"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/search.json"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: backfilled
---

# fix(search): apply Sent, Drafts and attachment filters in email search

[#11065](https://github.com/macro-inc/macro/pull/11065), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

#11050 made email search apply the Email view's Shared, Calendar, Read, Done and
Archived filters before pagination. Three surfaces still searched all mail:

- **Sent** and **Drafts** sent no scope, so a search there matched every thread,
  and the client could not tell a sent or draft thread from the rest.
- The **attachment filters** (PDFs, Images, Documents) had no service
  counterpart. The client trimmed each 100-hit page, so a mailbox whose first
  page held no matching attachment showed "No results" even when matches existed
  further down.

## Fix

Each filter means what the Email list means by it and is applied inside search,
before the page is cut, using one of the two mechanisms from #11050:

| Filter | Email list definition | How search applies it | Why |
|---|---|---|---|
| Sent | `latest_outbound_message_ts` is set (a present, untrashed sent message) | Allowlist per own inbox from `idx_email_threads_sent_view_link_ts_id`, at most 10,000 threads, else checked per hit | A bounded, indexed set, like Calendar |
| Drafts | a present, untrashed draft in the thread | Allowlist per own inbox from `idx_email_messages_drafts_view` | An inbox holds few drafts |
| Attachment kinds | any attachment of the thread, by MIME prefix | Checked per page of hits from `email_attachments`, refilling up to the existing 5-page bound | No index resolves it; see below |

```
EmailFilters { view: sent|drafts, attachments: [pdf|image|document] }
        │
        ├─ view ──────────► ThreadSet allowlist (Calendar, Sent, Drafts; sets intersect)
        │                     └─ past 10,000 threads: per-hit check instead
        └─ attachments ───► per-page state check + refill (read_until_page_kept)
```

**Attachment source.** The list's built-in tabs do not read the
`has_*_attachment` thread flags: their facet filters rows on the client by every
attachment of every message in the thread (`attachments_by_thread_ids`), matched
by the same MIME prefixes as `email_db_client`'s `*_MIME_PREFIXES`. Search reads
the same `email_attachments` rows with those prefixes, so it agrees with the
tabs whether or not an environment has run the flag backfill
(`backfill_link_attachment_kind_flags`). Saved views do read the flags; inside a
saved view the client intersects search hits with the view's own predicate, so
there the flags decide, as they do for the view's list.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/queries/email-query.test.ts`
- `apps/web/src/features/email-view/queries/use-email-query.test.ts`
- `crates/item_filters/src/ast/tests.rs`

## Prior art

_not recorded_
