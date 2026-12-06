---
pr: 8701
title: "fix(soup): show newly imported calls in Soup lists without a reload"
date: 2026-10-26
area: "soup"
crates:
  - "soup_realtime"
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/graphql/call-list-revalidation.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/call-list-revalidation.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "crates/soup_realtime/AGENTS.md"
severity: user-facing
source: enriched
---

# fix(soup): show newly imported calls in Soup lists without a reload

[#8701](https://github.com/macro-inc/macro/pull/8701), merged 2026-10-26.

## Symptom

Imported call records still needed a reload to appear in Soup after realtime call updates reached the client.

## Root cause

Calls had no local predicate projection, so a call patch could be cached without changing list membership. No mounted call-capable list revalidated on that patch.

## Fix

Route call updates from the Soup WebSocket into `call-list-revalidation.ts`. Refresh mounted list readers that can include calls and skip filters that explicitly rule them out.

## How it was found

Development validation of the earlier import event change showed that the list still needed a reload.

## Prevention

Add list-filter and WebSocket handling cases in `call-list-revalidation.test.ts` and `graphql-soup-websocket.test.ts`.

## Prior art

- [#8458](https://github.com/macro-inc/macro/pull/8458): Added the realtime call import update consumed by this fix.
