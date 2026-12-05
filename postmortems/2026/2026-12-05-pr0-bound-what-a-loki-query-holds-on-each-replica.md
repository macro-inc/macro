---
pr: 0
title: "fix(observability): bound what a Loki query holds on each replica"
date: 2026-12-05
area: "observability"
crates: []
paths:
  - "infra/k8s/observability/cluster/AGENTS.md"
  - "infra/k8s/observability/cluster/README.md"
  - "infra/k8s/observability/cluster/manifests/prod/loki/ConfigMap-loki.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/loki/StatefulSet-loki.yaml"
  - "infra/k8s/observability/cluster/modules/backends/loki.nix"
severity: internal
source: written
---

# fix(observability): bound what a Loki query holds on each replica

[#0](https://github.com/macro-inc/macro/pull/0), merged YYYY-MM-DD.

## Symptom

All three Loki replicas were OOMKilled within six minutes, each seconds after
a log search: a line filter (`|=`) over about six hours of
`deployment_environment="prod"`, limit 5000. Each replica restarted and
replayed its WAL.

## Root cause

Every replica runs every component, so queries spend the memory of the pods
that ingest, and nothing bounded what one query could hold. A subquery reads
chunks from S3 in batches of `max_chunk_batch_size` (50) and prefetches the
next batch, and decoding a prod chunk builds its structured-metadata symbol
table, several MB each: one hour of prod held about 0.5 GB live. Each replica
ran 4 subqueries at once and answered the ingester side of every querier's,
and the 1740 MiB GOMEMLIMIT under a 2 GiB limit could not stop live memory
past it. The intended cap of 4 subqueries per query (`max_query_parallelism`)
never applied: on a TSDB index the frontend uses `tsdb_max_query_parallelism`,
128 by default, so one search filled every querier.

## Fix

Two subqueries per replica (`querier.max_concurrent`), at most four per query
(`tsdb_max_query_parallelism`), ten chunks per batch, and a 4 GiB limit with a
2 GiB request, which raises the chart's GOMEMLIMIT with it. A broad search now
queues and runs slower instead of growing memory.

## How it was found

Restart counts and OOMKilled states on the pods, the replicas' Go heap metrics
in Mimir around each kill, and the same query shape replayed at 15 minutes to
1 hour with live-heap sampling and heap profiles, which put the memory in
decoded chunks' symbol tables.

## Prevention

No CI test can run prod's log volume. The proof replayed the incident's query
shape after the deploy, building up to six hours, with every replica up and no
restarts. Nothing alerts on a Loki replica restarting yet.

## Prior art

- [#12093](https://github.com/macro-inc/macro/pull/12093): Tempo's queriers ran
  out of memory on large reads at 1 GiB; only memory was raised.
- [#12235](https://github.com/macro-inc/macro/pull/12235): Tempo's querier then
  got GOMEMLIMIT and its concurrency cut from 20 to 5; Loki's query path was
  left at 2 GiB with a concurrency of 4.
- [#12242](https://github.com/macro-inc/macro/pull/12242): Mimir queues a whole
  dashboard's queries instead of running more at once, the same approach.
