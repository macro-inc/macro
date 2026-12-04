---
pr: 6891
title: "fix(soup): stop soup list refresh storms from notifications, agent sessions, and PR updates"
date: 2026-09-23
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/context/pending-session.ts"
  - "apps/web/src/features/next-soup/filters/query-filters.test.ts"
  - "apps/web/src/features/next-soup/filters/query-filters.ts"
  - "apps/web/src/lib/queries/agent-session/list-sync.test.ts"
  - "apps/web/src/lib/queries/agent-session/list-sync.ts"
  - "apps/web/src/lib/queries/agent-session/session-metadata-sync.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.ts"
  - "apps/web/src/lib/queries/soup/refresh.test.ts"
  - "apps/web/src/lib/queries/soup/refresh.ts"
  - "apps/web/src/lib/queries/storage/pr-mention-sync.test.ts"
  - "apps/web/src/lib/queries/storage/pr-mention-sync.ts"
severity: user-facing
source: backfilled
---

# fix(soup): stop soup list refresh storms from notifications, agent sessions, and PR updates

[#6891](https://github.com/macro-inc/macro/pull/6891), merged 2026-09-23.

## Symptom

_not recorded_

## Root cause

Since `enable-graphql-soup` went to 100% for `@macro.com` (2026-09-22 14:07 UTC), the prod read replica has been saturated by two soup streams from flag-on users. One is the Quick Access recently-viewed REST query (`aaeac60089729bba`). The other is the GraphQL inbox-unread query (`326ee9ca5caa5ad5`, `64b2cdf1a47761c0`, `65dd33f0801ffab3`, `569a1dc1dba8e8e0`). Together they used about 66,000 seconds of replica time since 14:00 UTC on 09-23. Flag-off users stayed flat.

Several client paths turned single events into refreshes of every list:

- `refetchSoupEntity` answers a REST-normalizer miss with an insert plus `invalidateAllSoup`. In GraphQL mode the lists never populate that normalizer, so every notification, item open, and channel send refetched every REST feed.
- `refreshAgentSessionLists` (#6749) network-refreshed every mounted GraphQL soup query on each agent-session event.
- `refreshAgentSessionLists` ran with no session id on every GitHub PR webhook and on every gateway websocket open, including page load. The missing id refetched every REST soup list.
- `refreshSoupEntities` refetched every REST list whenever a session id had no dependent query. In GraphQL mode that is almost every session.

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- New tests fail on the pre-fix code and pass after. They cover the GraphQL-mode miss, a created insert that refetches nothing, dependents-only refresh, no list refresh on socket open, no list sync on PR updates, and the opt-in matcher.
- `vitest` over next-soup, soup, agent-session, block-agent, agents-view, inbox-view, notification, core internal, Quick Access, sidebar-next, and storage: 1,344 passed.
- `bun run type-check` is clean. `just check` passes.
- Not exercised in a browser or against prod load. After deploy, `aaeac60089729bba` and `64b2cdf1a47761c0` should fall back toward Monday's peaks of about 570 and 370 executions per hour.


<div><a href="https://cursor.com/agents/bc-310752d8-fe16-47a1-9b66-c72e7d19b5a8?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-310752d8-fe16-47a1-9b66-c72e7d19b5a8&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
