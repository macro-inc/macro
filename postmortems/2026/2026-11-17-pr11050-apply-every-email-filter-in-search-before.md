---
pr: 11050
title: "fix(search): apply every email filter in search before pagination"
date: 2026-11-17
area: "search"
crates:
  - "email_db_client"
  - "entity_access"
  - "item_filters"
  - "opensearch_client"
  - "sdk"
  - "search_service"
  - "web"
paths:
  - ".sqlx/query-6de7539312a87a0002371ed729752533dede90da9f378146d317ec4578d2e839.json"
  - ".sqlx/query-a32495309092d559a4a547ee96a04752a276e2e2ef026b74c81708f0f6ad5091.json"
  - ".sqlx/query-f75c096e5dd2f79595576d03b05949d83ef49de7e0d695d4b6c0f52c98e067dd.json"
  - "apps/web/src/features/email-view/queries/email-query.test.ts"
  - "apps/web/src/features/email-view/queries/email-search.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.test.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/emailFilters.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/emailFiltersDone.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/index.ts"
  - "apps/web/src/lib/service-clients/service-search/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/emailFilters.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/emailFiltersDone.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/email_db_client/src/threads/mod.rs"
  - "crates/email_db_client/src/threads/search_filters.rs"
  - "crates/email_db_client/src/threads/search_filters/test.rs"
  - "crates/entity_access/src/outbound.rs"
  - "crates/entity_access/src/outbound/pg_access_repo.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/email_thread_shares.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/email_thread_shares/test.rs"
  - "crates/item_filters/src/ast/email.rs"
  - "crates/item_filters/src/ast/tests.rs"
  - "crates/item_filters/src/lib.rs"
  - "crates/opensearch_client/src/search/emails.rs"
  - "crates/opensearch_client/src/search/emails/test.rs"
  - "crates/opensearch_client/src/search/unified.rs"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/src/api/context.rs"
  - "crates/search_service/src/api/search/email.rs"
  - "crates/search_service/src/api/search/simple/filter.rs"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "crates/search_service/src/domain.rs"
  - "crates/search_service/src/domain/email_search.rs"
  - "crates/search_service/src/domain/email_search/test.rs"
  - "crates/search_service/src/outbound.rs"
  - "crates/search_service/src/outbound/email_search.rs"
  - "docs/agent-guide/email.md"
  - "packages/sdk/generated/search/types.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/search.json"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: backfilled
---

# fix(search): apply every email filter in search before pagination

[#11050](https://github.com/macro-inc/macro/pull/11050), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Email search ignored most of the filters the Email view sends with it. The
search service copied senders, recipients, inboxes, labels and importance into
the OpenSearch query and dropped `shared`, `email_thread_ids`, `calendar_only`,
`is_read` and `notification_filters`. On dev, searching a token that matches
four of the viewer's threads and two threads shared with them:

| Tab or facet | Sent | Server returned | Shown |
| --- | --- | --- | --- |
| Shared | `shared: only` | the viewer's own 4 threads | "No results" (the client drops the viewer's own) |
| Calendar | `calendar_only: true` | all 4 | all 4, 3 of them without an invitation |
| Unread | `is_read: false` | all 4 | the unread one, after the client re-filters; in a large mailbox, short or empty pages |
| Done | `notification_filters: [done]` | all 4 | the done one, after the client re-filters |
| Read-admission lookup | `email_thread_ids: [...]` | all 4 | – |

The Done facet also sent the wrong filter: the list's Done is the thread being
out of the inbox (`InboxVisible`), not its notification state. All four
threads above held an unseen notification, the archived one included, so
honouring the request as sent would have shown nothing.

## Fix

Each filter now means what the Email list query means by it, and is applied
before pagination:

```
request email_filters
  ├─ shared (include/only) ── entity_access grants to the caller's user,
  │                           channels and teams, outside their own inboxes
  │                           → thread id allowlist (≤ 10,000)
  ├─ email_thread_ids ─────── required thread ids (AND)
  ├─ calendar_only ────────── idx_email_threads_calendar_view per inbox
  │                           → thread id allowlist (≤ 10,000, else per hit)
  └─ is_read / done /         can each cover most of a mailbox:
     notification states      OpenSearch page → check its threads in Postgres
                              by id → next page, until 100 hits kept,
                              the results end, or 5 pages
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/queries/email-query.test.ts`
- `apps/web/src/features/email-view/queries/use-email-query.test.ts`
- `crates/item_filters/src/ast/tests.rs`

## Prior art

_not recorded_
