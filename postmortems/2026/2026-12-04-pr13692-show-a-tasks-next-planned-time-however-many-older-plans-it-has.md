---
pr: 13692
title: "fix(time-tracking): show a task's next planned time however many older plans it has"
date: 2026-12-04
area: "time-tracking"
crates:
  - "time_tracking"
  - "graphql_time_tracking"
  - "complete_graph"
  - "apps/web"
  - "apps/docs"
paths:
  - ".sqlx/query-557bd69bcd6163b58abe3b3fd9d3814db06b3d14747740bc679cf7d12ea6523b.json"
  - ".sqlx/query-ef8d769218c96282184709c2bb443631185cefdd8495f2243d6244c1a9c13f82.json"
  - ".sqlx/query-f7f02c8dbcb92c2b2919da2d0a065220f657ac7239da16517e0875bb787b0072.json"
  - ".sqlx/query-ffb20587fce0319542902867b3a177cbd4dde670a0e9eb57db2c4e17f67b419a.json"
  - "apps/docs/product/calendar.mdx"
  - "apps/docs/product/tasks.mdx"
  - "apps/web/src/features/time-tracking/core/planned-days.test.ts"
  - "apps/web/src/features/time-tracking/core/planned-days.ts"
  - "apps/web/src/features/time-tracking/queries/planned-sessions-read.test.ts"
  - "apps/web/src/features/time-tracking/queries/planned-sessions.test.ts"
  - "apps/web/src/features/time-tracking/queries/planned-sessions.ts"
  - "apps/web/src/features/time-tracking/queries/timer.test.ts"
  - "apps/web/src/features/time-tracking/queries/timer.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/planned-sessions.graphql"
  - "crates/complete_graph/src/schema.rs"
  - "crates/complete_graph/src/schema/test/time_entries.rs"
  - "crates/graphql_time_tracking/AGENTS.md"
  - "crates/graphql_time_tracking/src/inputs.rs"
  - "crates/graphql_time_tracking/src/planned.rs"
  - "crates/graphql_time_tracking/src/test.rs"
  - "crates/time_tracking/AGENTS.md"
  - "crates/time_tracking/src/domain/planned.rs"
  - "crates/time_tracking/src/domain/ports.rs"
  - "crates/time_tracking/src/domain/service/planned.rs"
  - "crates/time_tracking/src/domain/service/planned/test.rs"
  - "crates/time_tracking/src/inbound/axum_router/planned.rs"
  - "crates/time_tracking/src/outbound/pg_time_repo/planned.rs"
  - "crates/time_tracking/src/outbound/pg_time_repo/planned/test.rs"
  - "crates/time_tracking/src/test_support.rs"
  - "docs/agent-guide/tasks.md"
  - "static_assets/schema.graphql"
severity: user-facing
source: written
---

# fix(time-tracking): show a task's next planned time however many older plans it has

[#13692](https://github.com/macro-inc/macro/pull/13692), merged 2026-12-04.

## Symptom

On a task with more than 50 planned sessions, the Time pill could show no next planned time and the Time panel could leave the next session out, even though one was coming up.

## Root cause

The pill and panel read `taskPlannedSessions(taskId, limit: 50)`, the first page of the viewer's sessions on the task ordered from the earliest start, past ones included. The next session is chosen on the client from what was read, so once 50 older sessions came first, it was never read. The limit was applied before anything that selects the sessions the pill needs.

## Fix

`taskPlannedSessions` takes an optional `from`, applied in the repository query before the limit and the cursor: only sessions ending after it. The web passes the start of the device's day, so the first page holds today's sessions and everything after, and the next one is always on it. The write patches address the same read: they leave out a session that ended before today, move a session on or off the list when a move crosses today's start, and the timer's writes (a stop, Undo on a switch) name the same read. A web build that reaches a server from before `from` has the document refused, reads the task's sessions without it, and leaves out those that ended before today itself; the writes patch that list by the same rule.

## How it was found

Code review of the Time pill's next-session read, during the work that added planning from the keyboard and the pill.

## Prevention

`a_task_with_a_page_of_past_sessions_still_lists_the_next_one_from_an_instant` (domain service) reads a task with 50 past sessions: the first page misses the next one, the page from an instant lists it first. The repository and GraphQL tests cover the bound, the cursor within it and an unreadable `from`; the web tests check that planning, moving and the timer's writes patch the read from today's start, and leave a session that ended before it off; a refused `from` is read again without it.

## Prior art

- [#1157](https://github.com/macro-inc/macro/pull/1157): a message limit applied after chronological ordering hid the newest messages; the bound moved into SQL.
- [#368](https://github.com/macro-inc/macro/pull/368): a limit taken before the sort dropped records; sort and filter before the limit.
