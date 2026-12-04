---
pr: 10906
title: "fix(home): find the rows Home lists when searching"
date: 2026-11-16
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/home/queries/home-listed-search.test.ts"
  - "apps/web/src/features/home/queries/home-listed-search.ts"
  - "apps/web/src/features/home/queries/use-home-query.test.ts"
  - "apps/web/src/features/home/queries/use-home-query.ts"
  - "apps/web/src/features/home/work-feed/home-work-feed.ts"
  - "docs/agent-guide/home.md"
severity: user-facing
source: backfilled
---

# fix(home): find the rows Home lists when searching

[#10906](https://github.com/macro-inc/macro/pull/10906), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

On desktop, Home's list is the server work feed, but typing in **Search Home** switched the list to search-service hits and a local name pool that were both filtered by the older client-side Home membership rules (an outstanding notification, a two-week window, own activity). The feed lists rows those rules reject, so most rows on screen disappeared from the results: agent sessions, chats, tasks and documents without an open notification, channels, projects, pull requests, and mail older than two weeks.

## Fix

Home follows the precedent of Tasks, Drive and the Search view: name matches over what the view lists, combined with the search service's content hits. What differs is where "what the view lists" comes from. Those views can scope the search service to their list; the work feed's membership is decided on the server and the search service cannot express it. So the feed stays live while searching, and every loaded feed row whose name matches the query is listed first, in Home's order and under Home's type and read filters, followed by the remaining search hits.

The Watch tutorial row is hidden while the field has text, the same rule Email uses.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/home/queries/home-listed-search.test.ts`
- `apps/web/src/features/home/queries/use-home-query.test.ts`

## Prior art

_not recorded_
