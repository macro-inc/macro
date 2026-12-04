---
pr: 9207
title: "fix(graphql): reconnect a dead GraphQL socket when the app wakes"
date: 2026-11-02
area: "graphql"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-ws-recovery.test.ts"
severity: user-facing
source: backfilled
---

# fix(graphql): reconnect a dead GraphQL socket when the app wakes

[#9207](https://github.com/macro-inc/macro/pull/9207), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

An agent session left open on a phone overnight showed none of the night's messages when the app was opened in the morning.

Macro tasks:
- MACRO-4328

https://macro.com/app/task/01a1884f-0fbf-7350-abf8-b3b907a5a38d

An open session follows its log over the Soup GraphQL websocket and refetches the log whenever that socket reconnects (`subscribeGraphqlSoupReconnected`). While the phone sleeps, the network can drop the connection without a close frame. On wake the socket still reads as open, and the client had no keepAlive, so graphql-ws never noticed it was dead. The subscription heard nothing, no reconnect happened, and the session never refetched. A session opened fresh was not affected, because its log query goes over HTTP.

## Fix

```
foreground / online ──► ping ──► pong within 5 s ──► keep socket
                                  └─ no pong ──► terminate (4499, retried)
                                                  └─► reconnect ──► sessions resync their logs
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-ws-recovery.test.ts`

## Prior art

_not recorded_
