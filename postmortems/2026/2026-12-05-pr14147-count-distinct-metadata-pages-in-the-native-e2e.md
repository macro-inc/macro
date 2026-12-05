---
pr: 14147
title: "fix(desktop): count distinct metadata pages in the native E2E"
date: 2026-12-05
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/fixtures/server.test.ts"
  - "apps/web/tests/native/fixtures/server.ts"
  - "apps/web/tests/native/runner.ts"
severity: internal
source: written
---

# fix(desktop): count distinct metadata pages in the native E2E

[#14147](https://github.com/macro-inc/macro/pull/14147), merged 2026-12-05.

## Symptom

The full native Linux E2E suite failed intermittently with `5 !== 4` on the
metadata page count: the fixture served one metadata backfill page twice.

## Root cause

The runner asserted the number of metadata page requests. Any cache write that
lands while a backfill page is hydrating (the Email view's own queries, calendar
commits) bumps the native cache's write epoch and supersedes that hydration
(`graphql_cache_plugin/src/engine/access.rs`, `hydrate_since`); the soup
backfill then refetches the page by design. Which page, and whether at all,
depends on timing: 2 of 5 runs on unchanged main, with a different writer each
time.

## Fix

The fixture counts distinct pages (lane and offset) as well as raw requests,
and the runner asserts that every distinct page was served. The completion
checkpoints the runner waits on still show each page saved exactly once.

## How it was found

A nightly full run failed; repeated runs and temporary native logging of
cache writes and hydrations showed the superseding write was ordinary view
and calendar traffic, not a new write on every startup.

## Prevention

`server.test.ts` covers a refetched page counting once. The runner logs how
many pages were refetched.

## Prior art

- [#10806](https://github.com/macro-inc/macro/pull/10806): made backfills retry
  a superseded hydration instead of stopping; the refetch this test now allows.
- [#10888](https://github.com/macro-inc/macro/pull/10888): treats supersession as
  an expected, bounded cache outcome.
- [#12465](https://github.com/macro-inc/macro/pull/12465): an earlier native E2E
  failure fixed in the fixture rather than the app.
