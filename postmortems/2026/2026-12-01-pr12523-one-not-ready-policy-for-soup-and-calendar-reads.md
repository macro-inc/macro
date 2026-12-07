---
pr: 12523
title: "fix(cache-read): one not-ready policy for Soup and Calendar reads"
date: 2026-12-01
area: "cache-read"
crates:
  - "observability"
  - "web"
paths:
  - ".agents/rules/observability.md"
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/calendar/browser-test/calendar-routes.ts"
  - "apps/web/src/features/calendar/browser-test/graphql-occurrences.test.ts"
  - "apps/web/src/features/calendar/browser-test/graphql-occurrences.ts"
  - "apps/web/src/features/channels-view/by-id-owner-change.test.ts"
  - "apps/web/src/features/channels-view/worker-ui-invalidation.test.ts"
  - "apps/web/src/features/meetings/queries/upcoming-calendar-events.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/cache-result-metadata.ts"
  - "apps/web/src/lib/graphql-cache/exchange/live-query.ts"
  - "apps/web/src/lib/graphql-cache/exchange/network-revalidation-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/network-revalidation-exchange.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
  - "apps/web/src/lib/graphql-cache/host/visible-timeout.test.ts"
  - "apps/web/src/lib/graphql-cache/host/visible-timeout.ts"
  - "apps/web/src/lib/queries/cache-read-policy.test.ts"
  - "apps/web/src/lib/queries/cache-read-policy.ts"
  - "apps/web/src/lib/queries/cache-read.test.ts"
  - "apps/web/src/lib/queries/cache-read.ts"
  - "apps/web/src/lib/queries/calendar/calendars.ts"
  - "apps/web/src/lib/queries/calendar/first-sync.ts"
  - "apps/web/src/lib/queries/calendar/graphql/flag.ts"
  - "apps/web/src/lib/queries/calendar/graphql/network.ts"
  - "apps/web/src/lib/queries/calendar/graphql/range.ts"
  - "apps/web/src/lib/queries/calendar/graphql/readiness.ts"
  - "apps/web/src/lib/queries/calendar/graphql/sync-controller.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/fixtures.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/invalidation.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/network.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/range.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/readiness.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/sync-controller.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/viewport-behind.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/viewport.test-helpers.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/viewport.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/viewport.ts"
  - "apps/web/src/lib/queries/calendar/keys.ts"
  - "apps/web/src/lib/queries/calendar/mutations.ts"
  - "apps/web/src/lib/queries/calendar/occurrences.ts"
  - "apps/web/src/lib/queries/calendar/tests/cache-fallback.test.tsx"
  - "apps/web/src/lib/queries/calendar/tests/cache-notices.test.tsx"
  - "apps/web/src/lib/queries/calendar/tests/first-sync.test.tsx"
  - "apps/web/src/lib/queries/calendar/tests/handoff.test-helpers.ts"
  - "apps/web/src/lib/queries/calendar/tests/handoff.test.tsx"
  - "apps/web/src/lib/queries/calendar/tests/occurrences.test.ts"
  - "apps/web/src/lib/queries/calendar/tests/replaced-host.test.tsx"
  - "apps/web/src/lib/queries/calendar/tests/seeding.test.tsx"
  - "apps/web/src/lib/queries/favorites/graphql.test.tsx"
  - "apps/web/src/lib/queries/soup/graphql/active-queries.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/active-queries.ts"
  - "apps/web/src/lib/queries/soup/graphql/by-id-direct-read.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/by-id-paging.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/by-id-read.test-helpers.ts"
  - "apps/web/src/lib/queries/soup/graphql/by-id-read.ts"
  - "apps/web/src/lib/queries/soup/graphql/by-id-refresh-overlap.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/by-id-refresh.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/by-id-switch.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-by-id-read.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-soup-live-query.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.ts"
  - "apps/web/src/lib/queries/soup/items.ts"
  - "apps/web/src/lib/queries/subscribe-to-visible-cache-changes.test.ts"
  - "apps/web/src/lib/queries/subscribe-to-visible-cache-changes.ts"
  - "apps/web/src/lib/service-clients/service-storage/client.ts"
  - "apps/web/src/lib/urql-solid/create-urql-infinite-query.refetch.test.tsx"
  - "apps/web/src/lib/urql-solid/create-urql-infinite-query.revalidation-races.test.tsx"
  - "apps/web/src/lib/urql-solid/create-urql-infinite-query.revalidation.test.tsx"
  - "apps/web/src/lib/urql-solid/create-urql-infinite-query.test-helpers.ts"
  - "apps/web/src/lib/urql-solid/create-urql-infinite-query.test.tsx"
  - "apps/web/src/lib/urql-solid/infinite-page-reads.ts"
  - "apps/web/src/lib/urql-solid/infinite-query-observer.ts"
  - "apps/web/src/lib/urql-solid/infinite-selection.ts"
  - "apps/web/src/lib/urql-solid/paged-network-revalidation.ts"
  - "apps/web/src/lib/urql-solid/query-observer.ts"
  - "apps/web/src/lib/urql-solid/send-order.ts"
  - "apps/web/src/lib/urql-solid/types.ts"
  - "apps/web/tests/calendar-team/README.md"
  - "apps/web/tests/calendar-team/browser.ts"
  - "apps/web/tests/email-e2e/README.md"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/channels.md"
  - "packages/observability/README.md"
  - "packages/observability/src/config.ts"
  - "packages/observability/src/index.ts"
  - "packages/observability/src/logging.test.ts"
  - "packages/observability/src/logging.ts"
severity: user-facing
source: enriched
---

# fix(cache-read): one not-ready policy for Soup and Calendar reads

[#12523](https://github.com/macro-inc/macro/pull/12523), merged 2026-12-01.

## Symptom

The Chat sidebar could fail a by-ID read during a cache owner handoff. Calendar could also show an empty week for several seconds before falling back.

## Root cause

Soup could not build the server input until the local cache answered, and Calendar used its own three-second REST fallback.

## Fix

Use `cache-read-policy.ts` and `cache-read.ts` to give the cache one second of visible time before a direct server read. Adopt the policy for Soup and Calendar and move direct Calendar reads to GraphQL.

## How it was found

Production telemetry showed by-ID errors around cache owner handoffs and repeated Calendar fallback deadline warnings.

## Prevention

`queries/cache-read-policy.test.ts`, `channels-view/by-id-owner-change.test.ts`, and `queries/calendar/tests/cache-fallback.test.tsx` cover policy, handoff, and viewport fallback.

## Prior art

- [#7734](https://github.com/macro-inc/macro/pull/7734): Added an earlier Calendar fallback for slow cache startup.
- [#12413](https://github.com/macro-inc/macro/pull/12413): Contained the shared read policy included in this combined fix.
- [#12426](https://github.com/macro-inc/macro/pull/12426): Contained the Calendar integration included in this combined fix.
