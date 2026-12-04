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
source: backfilled
---

# fix(cache-read): one not-ready policy for Soup and Calendar reads

[#12523](https://github.com/macro-inc/macro/pull/12523), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

A read whose cache is not ready had no single policy. Soup's by-ID reads (the Chat sidebar's 500-ID channel batches) had no server input until the cache said which IDs it lacked, so an owner handoff mid-read threw `GraphQL Soup input became unsupported`: 609 times in 14 days in production, all from the by-ID channel list, in 72 bursts, 69 of them right after an owner handoff timeout. Calendar had its own policy: a viewport waited three seconds of wall time on a stalled cache before it read REST (831 `cache_fallback` deadline warnings over a week, each a week that stayed empty for three seconds), and its reads without the cache used REST while the cache syncs the same weeks over GraphQL.

This collapses the five stacked PRs that fix it into one: name the error's causes, replace the throw with one policy (wait for the cache for one second of visible time, then read the server directly), move Calendar onto it, then read Calendar's direct weeks over GraphQL and drop the client's REST occurrences read.

## Fix

- `queries/cache-read-policy.ts`, `queries/cache-read.ts`: the deadline (one second of visible time), the direct read's 30 s bound and outcomes, the per-tab read summary and span fields, shared by Soup and Calendar.
- `soup/graphql/by-id-read.ts`, `create-by-id-read.ts`, `create-soup-live-query.ts`: the by-ID read chain, its direct read and the switch to the cache's answer.
- `graphql-cache/exchange/network-revalidation-exchange.ts`: `skipNetworkRevalidation` for direct reads.
- `urql-solid`: send numbering (`send-order.ts`), the shown answer, paging that no longer stalls after a page throws, `paged-network-revalidation.ts`'s `readSince`.
- `calendar/graphql/viewport.ts`, `range.ts`, `readiness.ts`, `sync-controller.ts`, `occurrences.ts`, `mutations.ts`, `calendars.ts`, `network.ts`, `first-sync.ts`: Calendar on the policy, then on GraphQL.
- `service-storage/client.ts`: `listCalendarOccurrences` deleted.
- `@macro-inc/observability`: `AttributedError`.
- Docs: the cache plan, `apps/web/AGENTS.md`, `features/calendar/AGENTS.md`, the observability rule, the channels and calendar agent guides, the email e2e and calendar team READMEs.

## How it was found

_not recorded_

## Prevention

Carried from the originals, measured on their heads (the resolutions above change the refresh path a write's revalidation takes, not the reads these measure, so they were not rerun):

- https://github.com/macro-inc/macro/pull/12413, forced owner handoff on a local stack, 9 runs per size and arm, 3,500 (N) and 7,000 (2N) channels: not-ready errors 7 and 16 on the base, 0 and 0 here; the rail is without skeletons for good later by a median 0.04 s at N and 0.5 s at 2N, and the second tab sends a median 4 (N) and 15 (2N) more Soup requests in its first 30 s.
- https://github.com/macro-inc/macro/pull/12426, scripted viewport reads with fake timers, 4 and 8 viewports: an owner handoff that holds every read settles at 1,150 ms (3,150 ms before); offline with the cache answering at 8 s the week shows at 8,000 ms (failed at 6,150 ms before); at most one server read per viewport. A change reread that raced the server ran 6 REST reads and 6 deltas in 8.5 s and kept going; it now reads REST once.
- https://github.com/macro-inc/macro/pull/12427, production server time over 7 days: `CalendarOccurrences` p50 15 ms, p90 49 ms, p99 151 ms against REST's 14, 44 and 170 ms.

On this head: the web type check is clean; `just check` passes over this PR's changes; the web suites for queries, urql-solid, graphql-cache, the service clients, core, Calendar, meetings, channels, CRM, Mail, Home, notifications, Soup views, databases, settings and the universal input pass: 16,767 passed and 1 skipped of 16,769, and the remaining one, the CRM architecture test that walks the whole source tree, timed out at 5 s on a loaded machine and passes alone; after the last merge of `main`, the suites its new commits touch (CRM, command, Soup views, universal input, core, channels, Soup queries, Calendar) pass, 7,281 of 7,281; `@macro-inc/observability`'s tests pass. The calendar browser tests, which answer the GraphQL read and now `main`'s color routes, pass (19 of 19).

CI: the first attempt's `Web App / Typecheck` job failed before checking anything, when `bun install` crashed (Bun 1.3.13 segmentation fault, exit 132); the failed jobs were rerun.

## Prior art

_not recorded_
