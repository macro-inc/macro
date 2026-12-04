---
pr: 7007
title: "fix(comments): catch up on comments missed while the tab was in the background"
date: 2026-09-25
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/messages/tests/subscription.test.ts"
  - "apps/web/src/lib/service-clients/service-connection/client.ts"
  - "apps/web/src/routes/Root.tsx"
severity: user-facing
source: enriched
---

# fix(comments): catch up on comments missed while the tab was in the background

[#7007](https://github.com/macro-inc/macro/pull/7007), merged 2026-09-25.

## Symptom

Document or task Discussion could miss comments posted after a tab spent more than a minute in the background.

## Root cause

Entity heartbeats ran only while focused, and the gateway stopped routing after 60 seconds without activity. The Discussion query stayed fresh indefinitely and did not refetch on focus.

## Fix

`service-connection/client.ts` tracks the last open or ping and pings watched entities when focus returns. It also runs their catch-up callbacks when the previous timestamp fell outside the gateway window. `Root.tsx` mounts the focus handler.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/messages/tests/subscription.test.ts` adds focus catch-up and invalidation coverage.

## Prior art

- [#4821](https://github.com/macro-inc/macro/pull/4821): Earlier catch-up work for missed events after websocket reconnect.
