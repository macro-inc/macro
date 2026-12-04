---
pr: 13580
title: "fix(email): keep typing in a draft when a settings request has failed"
date: 2026-12-04
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/queries/gate.test.tsx"
  - "apps/web/src/lib/queries/gate.ts"
severity: user-facing
source: written
---

# fix(email): keep typing in a draft when a settings request has failed

[#13580](https://github.com/macro-inc/macro/pull/13580), merged 2026-12-04.

## Symptom

After Keep editing on a draft whose discard failed, most of the words typed next never reached the draft: the editor kept losing focus and the keys went to page shortcuts. The email e2e test for Keep editing failed intermittently on CI.

## Root cause

`queryReadyGate` read `query.data` for any query that was not pending, including one whose first load had failed. In solid-query, reading `.data` before a query has data reads its internal Solid resource, which enlists the reader's `<Suspense>` boundary; each later refetch of that resource shows the boundary's fallback. The split's file menu gates the agent-session notification settings this way and rebuilds the query's options on every quick-access change. Once that request had failed, every such change flashed the whole view's loading fallback and took the editor off the page. Keep editing sets off a burst of those changes.

## Fix

`queryReadyGate` also stops at a query whose first load failed (`isLoadingError`), so it never reads data that is not there. A query that fails after it had data keeps showing that data.

## How it was found

A browser walk of the flow in the email e2e stack, where the settings request returns 404, logged the composer leaving the page on every draft write. A debug bundle that recorded where each Suspense registration was read pointed through the source maps to the file menu's settings query and the gate.

## Prevention

`gate.test.tsx` counts Suspense fallbacks while the options of a query whose first load failed change; it fails on the old gate.

## Prior art

- [#6840](https://github.com/macro-inc/macro/pull/6840): moved the gate from `isLoading` to `isPending` because disabled and paused queries also suspend on a data read; failed first loads were the state still missing.
- [#8194](https://github.com/macro-inc/macro/pull/8194) postmortems/2026/2026-10-19-pr8194-keep-pr-mentions-from-suspending-the-composer.md: a failed request let a composer read data it did not have and suspend; fixed by adding the gate there.
- [#6493](https://github.com/macro-inc/macro/pull/6493) postmortems/2026/2026-09-16-pr6493-gate-query-reads-until-ready.md: channel views suspended on early query reads; fixed by gating them.

Pattern: reading solid-query data before a query has any enlists the nearest Suspense boundary.
