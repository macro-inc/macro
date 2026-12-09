---
pr: 13515
title: "fix(graphql-cache): end a write its page holds for the handshake"
date: 2026-12-06
area: "graphql-cache"
crates:
  - "web"
paths:
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/checker/README.md"
  - "apps/web/src/lib/graphql-cache/checker/explore.ts"
  - "apps/web/src/lib/graphql-cache/checker/handover-plants.checker.test.ts"
  - "apps/web/src/lib/graphql-cache/checker/known-violations.ts"
  - "apps/web/src/lib/graphql-cache/checker/properties.ts"
  - "apps/web/src/lib/graphql-cache/checker/scenarios.ts"
  - "apps/web/src/lib/graphql-cache/checker/world.ts"
  - "apps/web/src/lib/graphql-cache/host/read-availability.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-core.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.ts"
  - "postmortems/2026/2026-12-06-pr13515-end-a-write-its-page-holds-for-the-handshake.md"
severity: user-facing
source: written
---

# fix(graphql-cache): end a write its page holds for the handshake

[#13515](https://github.com/macro-inc/macro/pull/13515), merged 2026-12-06.

## Symptom

While a cache owner change held up a page's handshake with the coordinator, a
cache write from that page (a query result, a calendar commit, a mutation's
enqueue) could wait without end, and with it `fetchCached` and the caller.

## Root cause

`CacheReadAvailability.waitUntilReady` armed its deadline for read-only requests
only. Writes relied on the coordinator's 30 s refusal of queued writes, but a
write the page holds before the handshake ends never reaches the coordinator's
queue, so nothing bounded it.

## Fix

A refusable write (the coordinator's own definition, now shared from
`host/read-availability.ts`) held for the handshake ends after
`QUEUED_WRITE_TIMEOUT_MS` of visible time with `write-not-admitted`. It was never
sent, so it cannot be lost or sent twice; the exchange returns it as the
mutation's error. Removals and settlements keep waiting.

## How it was found

Code reading, then a handover-checker probe that measured each page's longest
wait per fault: drafts waited 300 s under a stalled asset load or a crashed first
engine.

## Prevention

`worker-host.test.ts` "refuses a write unsent once it waited thirty visible
seconds for a handshake an owner change holds up" fails on the old code. The
handover checker gains L4 (a live page's read settles within 30 s and its draft
within 65 s of its visible time), with a plant that removes the bound. A draft
already sent to a coordinator that stops running is a recorded known violation.

## Prior art

- [#12023](https://github.com/macro-inc/macro/pull/12023): bounded handover waits and refused writes queued 30 s at the coordinator; the page-side hold was left unbounded.
- [#10595](https://github.com/macro-inc/macro/pull/10595): bounded a Cmd+K search's wait for an owner change; same missing-deadline class, for a read.
- [#12132](https://github.com/macro-inc/macro/pull/12132): pinged the coordinator when an authority read timed out.
