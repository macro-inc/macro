---
pr: 12100
title: "fix(calendar): land a create that settled while the cache was paused"
date: 2026-11-25
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/graphql-cache/host/worker-host.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/mutations.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/mutations.test.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): land a create that settled while the cache was paused

[#12100](https://github.com/macro-inc/macro/pull/12100), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

A create queued in the calendar learns its server id by reading it from the local cache when the queue settles it. A paused cache tells of the settlement before it can be read, so that read is refused. The refusal was taken for "no server id": the create counted as landed without one, and an edit from a dialog opened before it landed was sent with the local id, which the server never issued.

It came from merging two changes: the paused cache (#12023) and creates that settle after their dialog closed (#12053).

## Fix

- A confirmed create stays pending until a host that serves has told its server id. Any read that fails leaves it so: the cache is asked again when the host's owner is ready (`onOwnerReady`), by the host that replaces it, and by an edit that is refused meanwhile with "still being created".
- A read that outlives its tracking (a sign-out, a replaced host) lands nothing, and a second read of the same create tells nobody again.
- A create whose own answer carries no id stays pending too while the cache has no host to ask.
- A create that settles and whose call then fails is forgotten, instead of being asked for by every later host.
- A create that settles while its call is out, and whose call then turns out to be queued, lands when the call returns.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/host/worker-host.test.ts`
- `apps/web/src/lib/queries/calendar/graphql/tests/mutations.test.ts`

## Prior art

_not recorded_
