---
pr: 8165
title: "fix(email): stop Signal rows flickering and jumping after mark done"
date: 2026-10-19
area: "email"
crates:
  - "complete_graph"
  - "email"
  - "graphql_email"
  - "web"
paths:
  - ".sqlx/query-93c78ea025d39443fcf9618fafa4c734b23ef5854b64233a196d19241a4e0eb6.json"
  - "apps/web/src/features/block-email/util/emailHotkeys.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.test.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.ts"
  - "apps/web/src/features/next-soup/actions/use-entity-action-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/actions/use-entity-action-hotkeys.ts"
  - "apps/web/src/lib/queries/access-requests/requests.test.ts"
  - "apps/web/src/lib/queries/email/graphql/draft.test.ts"
  - "apps/web/src/lib/queries/email/graphql/mapper.test.ts"
  - "apps/web/src/lib/queries/email/graphql/optimistic-thread.ts"
  - "apps/web/src/lib/queries/email/graphql/thread.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/active-queries.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/active-queries.ts"
  - "apps/web/src/lib/queries/soup/graphql/done-projection.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/done-projection.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.ts"
  - "apps/web/src/lib/queries/soup/graphql/mail-view.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/mail-view.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/soup.graphql"
  - "apps/web/src/lib/urql-solid/create-urql-infinite-query.test.tsx"
  - "apps/web/src/lib/urql-solid/infinite-query-observer.ts"
  - "crates/complete_graph/AGENTS.md"
  - "crates/complete_graph/src/edges.rs"
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/email/src/domain/models/thread.rs"
  - "crates/email/src/outbound/email_pg_repo/thread.rs"
  - "crates/graphql_email/src/loaders/test.rs"
  - "crates/graphql_email/src/objects.rs"
  - "docs/agent-guide/email.md"
  - "static_assets/schema.graphql"
severity: user-facing
source: backfilled
---

# fix(email): stop Signal rows flickering and jumping after mark done

[#8165](https://github.com/macro-inc/macro/pull/8165), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

Jackson reported emails he marks done in Signal "randomly appearing and disappearing"; the same recording shows rows jumping to the wrong date group and, in a second clip, the list collapsing and the scroll position jumping while scrolling. Evidence from the investigation:

- His `graphql_cache.soup_authority` spans flip network → stale-fallback → local → network eleven times in three minutes, with several local evaluations ending `incomplete`. The Signal list renders from whichever of three sources is authoritative at the moment (live server page, normalized-cache re-read of that page, local OPFS index page), and they disagree.
- The dev database shows every row that flashed to the wrong date had `reminder_returned_at` later than `latest_inbound_message_ts`. Signal sorts by the greater of the two; the ALL view (and the mail backfill, which runs for everyone with `emailView: 'ALL'`) sorts by `latest_non_spam_message_ts`, and that value had overwritten `sortTs` on the shared record.
- The prod database shows bursts of 7 and 30 archives inside one second: a held E key auto-repeats, and nothing guarded against it. Each archive also refetched the whole loaded page chain.
- `cloud-storage-service` Soup requests took 1.8 to 2.3 s during his session (901 runtime-starvation warnings that day), which is why the stale sources stayed on screen for seconds in prod and only blink for ~300 ms on dev.

## Fix

Each commit removes one of the ways the list disagrees with itself; none changes server behavior.

```
held E ──▶ N archives/s ──▶ N chain refetches ──▶ pending requests pile up
                │                                       │
   (1) one per press                      (5) one in flight + one follow-up

archive commits ──▶ cache re-read of the Signal page
                        ├─ rows dated by another view's sortTs  ──▶ (2) derive INBOX key from record fields
                        └─ archived row still in page membership ──▶ (3) hide until the page drops it
refresh ──▶ page 0 cursor changed ──▶ later pages destroyed ──▶ (4) swap each page in only once it has rows
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/queries/use-email-query.test.ts`
- `apps/web/src/features/next-soup/actions/use-entity-action-hotkeys.test.ts`
- `apps/web/src/lib/queries/access-requests/requests.test.ts`
- `apps/web/src/lib/queries/email/graphql/draft.test.ts`
- `apps/web/src/lib/queries/email/graphql/mapper.test.ts`
- `apps/web/src/lib/queries/email/graphql/thread.test.ts`
- `apps/web/src/lib/queries/soup/graphql/active-queries.test.ts`
- `apps/web/src/lib/queries/soup/graphql/done-projection.test.ts`
- `apps/web/src/lib/queries/soup/graphql/items.test.ts`
- `apps/web/src/lib/queries/soup/graphql/mail-view.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts`
- `apps/web/src/lib/urql-solid/create-urql-infinite-query.test.tsx`

## Prior art

_not recorded_
