---
pr: 13044
title: "fix(soup): read mounted queries again after a socket break"
date: 2026-12-04
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/notification/graphql/shared-notification-query.ts"
  - "apps/web/src/lib/queries/notification/tests/shared-notification-query.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "docs/agent-guide/soup-live-updates.md"
  - "postmortems/2026/2026-12-04-pr13044-read-mounted-queries-again-after-a-socket-break.md"
severity: user-facing
source: written
---

# fix(soup): read mounted queries again after a socket break

[#13044](https://github.com/macro-inc/macro/pull/13044), merged 2026-12-04.

## Symptom

After the Soup websocket dropped and reconnected, mounted views served by the
normalized cache kept what they showed before the break: a change pushed while
the socket was down never reached them until a reload, a cache resume or some
later write.

## Root cause

Soup patches are pushed with no resume cursor, so nothing replays what was
sent while the socket was down. The cache engine's `onUpdatesMissed` refetch
was bound only to a cache resume; a socket reconnect triggered nothing for
cache queries. Only mail lists (`email.lists.catch_up`) and readers with their
own reconnect listeners caught up.

## Fix

`createGraphqlSoupSubscriptionsLifecycle` takes `onUpdatesMissed` and calls it
once per break, after the server listens again (`SUBSCRIBE_REGISTRATION_MS`
plus a random spread over `MISSED_UPDATES_SPREAD_MS`), deferred while the tab
is hidden and skipped offline. A subscription set that ended and reattaches
on an open socket counts as a break too, and moves any read still waiting
(on its timer or for a hidden tab) after the new registration. `graphql-soup.ts` binds it to the active-query refetch. The
notification reader's own reconnect read now runs only without a cache host,
so it is not read twice.

## How it was found

An audit of reads that bypass the normalized cache, which listed which
readers catch up after a reconnect and which do not.

## Prevention

`graphql-soup-websocket.test.ts` covers the first connection (no read), a
reconnect, the spread, coalescing across flaps, close and dispose, a hidden
tab, a reattach during the wait or while a hidden tab holds the read, and a
reattach with no break before it; `graphql-soup.test.ts` checks the
binding and the offline case. A replay with old cursors can still drop a row
from a list with later pages loaded; that is listed as a known limitation on
the PR.

## Prior art

- [#12749](https://github.com/macro-inc/macro/pull/12749) postmortems/2026/2026-12-01-pr12749-show-mail-that-arrived-while-realtime-updates.md: reconnect re-read only some lists; mail got its own catch-up, which this extends to every cache query.
- [#8276](https://github.com/macro-inc/macro/pull/8276) postmortems/2026/2026-10-19-pr8276-revalidate-cached-messages-after-reconnect.md: cached channel messages needed a revalidation on reconnect for the same missing-push reason.
- [#8954](https://github.com/macro-inc/macro/pull/8954) postmortems/2026/2026-10-28-pr8954-preserve-notifications-and-batch-resume-refreshes.md: resume refreshes were batched to avoid a read storm, which the spread here also guards against.
- Pattern: pushes with no resume cursor need an explicit catch-up read on every path that can lose them.
