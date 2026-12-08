---
pr: 14652
title: "fix(tasks): read a task's dependencies once and batch them per sync page"
date: 2026-12-07
area: "tasks"
crates:
  - "graphql_properties"
  - "graphql_soup"
  - "complete_graph"
  - "document_storage_service"
  - "web"
paths:
  - "crates/graphql/graphql_properties/src/task_dependencies.rs"
  - "crates/graphql/graphql_properties/src/task_dependencies/test.rs"
  - "crates/graphql/graphql_properties/src/mutations.rs"
  - "crates/graphql/graphql_properties/src/lib.rs"
  - "crates/graphql/graphql_soup/src/objects.rs"
  - "crates/graphql/graphql_soup/src/resolvers.rs"
  - "crates/graphql/complete_graph/src/edges.rs"
  - "services/document_storage_service/src/api/graphql_soup.rs"
  - "static_assets/schema.graphql"
  - "apps/web/src/features/property/queries/task-dependencies.ts"
  - "apps/web/src/features/property/views/task-dependency-pills.tsx"
  - "apps/web/src/features/property/views/task-status-blockers.tsx"
  - "apps/web/src/features/block-md/component/InlineTaskProperties.tsx"
  - "apps/web/src/lib/service-clients/service-storage/graphql/entity-properties.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/task-dependencies.graphql"
  - "apps/web/src/lib/queries/properties/graphql/task-dependency-source.test.ts"
severity: user-facing
source: written
---

# fix(tasks): read a task's dependencies once and batch them per sync page

[#14652](https://github.com/macro-inc/macro/pull/14652), merged 2026-12-08.

## Symptom

Opening a task took about twice as long as before task dependencies shipped
(local warm open: 440 ms before, 889 ms after, 466 ms with this fix; dev
p50 2.8 s, p95 10 s). The
background Soup sync stream that runs while a task is open also slowed
(dev stream p50 12.8 s to 25.2 s).

## Root cause

Three things added by the dependency feature (#11844):

- `TaskDependencyPills` mounted in two places in `InlineTaskProperties`: on
  its own until the properties arrived, then beside the inline Status. The
  switch remounted it, so its `cache-and-network` `TaskDependencies` read and
  `TaskDependencyStates` batch ran again, and its
  `tasks.dependencies.detail` view phase was cancelled and restarted on every
  open. Status badges, the side panel and the editor each ran their own
  `TaskDependencies` read beside `EntityProperties`, which already selected
  the same state.
- The pills held the view open (`usePending`) until the related states,
  fetched only after the primary read, had arrived.
- Every Soup item selected `taskDependencies`. On stream pages the loader's
  1 ms window caught 3 to 6 items, so a page made dozens of batches, each
  with two permission checks and a second read of the tasks' properties.

## Fix

- Dependency readers share the task's `EntityProperties` read cache-first;
  it now carries the task's state with `blockerTasks` (new) and
  `dependentTasks`. A related state is read on its own only for a reference
  a write added after that read. The Soup cache cannot answer `soupEntity`
  reads, so the inline task host starts that query at mount and provides it
  to the readers under it. The pills no longer gate the view and mount once.
- Dependency states read properties through the request's property loader,
  shared with the item's `properties` edge.
- Stream pages turn on the dependency loader's cache and `prefetch_page`
  loads the page's task states in one batch. List rows keep
  `taskDependencies` for their Blocked badges.

## How it was found

Local traces and request capture of task opens on a seeded stack, compared
against the commit before #11844, then dev perf traces in Datadog.

## Prevention

- `task-dependency-source.test.ts`: four dependency readers on one task send
  one `EntityProperties` read and no `TaskDependencyStates`, at 50 and 100
  related tasks; a reader mounting under the host after its read sends none;
  a reference added after the read is read alone.
- `task_dependencies/test.rs`: a task's state and its `properties` edge make
  one property read; a cached page loads its task states in one batch;
  `blockerTasks` returns only visible, readable blockers.

## Prior art

- #9119: a remount in `InlineTaskProperties` refetched the title-row chips'
  queries; the same host remounted the dependency pills here.
- #9756: a restarted `cache-and-network` opening read held a view; here the
  restarted read was a secondary one the view waited on.
- #10827 and #10781: per-item reads on list pages and in a Soup consumer,
  fixed by batching per page as done here.
