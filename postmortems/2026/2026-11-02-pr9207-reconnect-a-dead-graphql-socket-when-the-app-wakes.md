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
source: enriched
---

# fix(graphql): reconnect a dead GraphQL socket when the app wakes

[#9207](https://github.com/macro-inc/macro/pull/9207), merged 2026-11-02.

## Symptom

A phone left on an agent session overnight could miss messages after the app returned to the foreground.

## Root cause

The GraphQL socket could stay marked open after losing its network path, and the session only refetched after reconnect.

## Fix

Ping on foreground or network resume and terminate a socket that fails to pong within five seconds. Make the termination retryable in `graphql-soup-websocket.ts` so reconnect drives session refetch.

## How it was found

_not recorded_

## Prevention

`service-storage/graphql-ws-recovery.test.ts` covers liveness and recovery on resume.

## Prior art

- [#8030](https://github.com/macro-inc/macro/pull/8030): Implemented native GraphQL socket recovery.
