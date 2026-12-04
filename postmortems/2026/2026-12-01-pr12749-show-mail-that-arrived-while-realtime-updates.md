---
pr: 12749
title: "fix(email): show mail that arrived while realtime updates were down"
date: 2026-12-01
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/lib/queries/soup/graphql/active-queries.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/active-queries.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-soup-live-query.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.ts"
  - "apps/web/src/lib/queries/soup/graphql/mail-list-revalidation.ts"
  - "apps/web/src/lib/queries/soup/items.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "apps/web/src/lib/urql-solid/create-urql-infinite-query.test.tsx"
  - "apps/web/src/lib/urql-solid/infinite-query-observer.ts"
  - "apps/web/src/lib/urql-solid/types.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): show mail that arrived while realtime updates were down

[#12749](https://github.com/macro-inc/macro/pull/12749), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

New mail reaches open lists through the Soup GraphQL websocket: each pushed thread is written into the local cache, which every Mail list evaluates, whichever view is on screen. Nothing pushed while that socket is down, or while its subscriptions are detached, ever reaches the cache. After a reconnect only attachment-filtered Mail lists read the server again, so Inbox, All mail, Signal/Noise, saved views and Home's mail lists kept missing that mail until the list was opened again or the page reloaded. To the user, new mail "doesn't show up until a refresh", and seems to load only once Mail is opened. Meanwhile the Mail unread dot, which comes from notifications and is re-read on reconnect, shows mail the list doesn't have.

Dead sockets are common. In production, the check the app runs when it returns to the foreground or comes back online found a dead socket, and reconnected it, in about half of the checks on web and in about 40% in the desktop app (7 days).

Measured on a local stack with the Gmail emulator:

| Case | Before | After |
| --- | --- | --- |
| Mail open, socket healthy | on screen 0.8 s after the mail is stored; two Mail splits in the same frame | same |
| Mail open in two splits through a socket break (offline, socket closed as the liveness check closes it, mail delivered, back online) | still missing 90 s after the reconnect; shows only after leaving Mail and coming back, or a reload | shows in both splits once the pass runs, 5 to 10 s after the reconnect |
| Same at 390 px, touch | missing 60 s after the reconnect | shows after the reconnect |

## Fix

```
socket reconnects ───────────────┐
subscriptions reattach on a      ├─► wait SUBSCRIBE_REGISTRATION_MS (server listening again) plus a random
socket that stayed open ─────────┘     0-5 s spread (later breaks restart the wait), and for the tab to be visible
                                                    │
                                                    ▼
                         one pass: each mounted list whose GraphQL input has an emailView
                         reads its first page again (network-only), and later loaded
                         pages only if the new first page moved where they start
                         (a break ending during a pass gets one more pass after it,
                          once that break's server listens and the tab shows;
                          a pass stops waiting after 30 s; one that did not read every
                          list is tried once more 30 s later, unless a later break's
                          pass is already due)
```

The first connection and a cache resume (which already reads every active query again) start no pass. A list that isn't mounted reads the server when it mounts, as before.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/soup/graphql/active-queries.test.ts`
- `apps/web/src/lib/queries/soup/graphql/items.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts`
- `apps/web/src/lib/urql-solid/create-urql-infinite-query.test.tsx`

## Prior art

_not recorded_
