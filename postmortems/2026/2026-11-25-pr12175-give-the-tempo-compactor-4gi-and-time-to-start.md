---
pr: 12175
title: "fix(observability): give the Tempo compactor 4Gi and time to start"
date: 2026-11-25
area: "observability"
crates: []
paths:
  - "infra/k8s/observability/cluster/manifests/prod/tempo/Deployment-tempo-compactor.yaml"
  - "infra/k8s/observability/cluster/modules/backends/tempo.nix"
severity: internal
source: backfilled
---

# fix(observability): give the Tempo compactor 4Gi and time to start

[#12175](https://github.com/macro-inc/macro/pull/12175), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Tempo compaction has not run since the cluster took over: the backlog is 13k blocks. After #12093 the compactor fails two ways. At its 2.5Gi limit it still runs out of memory seconds into compacting. When it doesn't, the liveness probe kills it before it is ready: it waits a minute for its ring and then reads the whole blocklist (about 14s) before `/ready` answers, past the chart's probe (60s delay, three misses).

## Fix

- Compactor memory: request 4Gi, limit 6Gi. It needs the m7g.xlarge node group (added in a separate change) to schedule.
- Only the compactor's liveness probe waits 180s instead of 60s, through the chart's per-component `livenessProbe`; the other Tempo components and the shared config are unchanged, so nothing else restarts.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
