---
pr: 12242
title: "fix(observability): queue a whole dashboard's queries in Mimir"
date: 2026-11-25
area: "observability"
crates: []
paths:
  - "infra/k8s/observability/cluster/manifests/prod/mimir/ConfigMap-mimir.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/mimir/StatefulSet-mimir.yaml"
  - "infra/k8s/observability/cluster/modules/backends/mimir.nix"
severity: internal
source: backfilled
---

# fix(observability): queue a whole dashboard's queries in Mimir

[#12242](https://github.com/macro-inc/macro/pull/12242), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Mimir queues each query's work, after sharding and time splitting, and refuses with 429 once 100 parts are queued on a pod. A Grafana dashboard loads every panel at once: the agents dashboard sends 43 queries, and one Mimir pod refused 38 of them, so most of its panels show an error instead of data.

## Fix

- Mimir queues up to 2000 query parts per pod (`query_scheduler.max_outstanding_requests_per_tenant`). In a local replay, two loads of that dashboard at once fit. How many queries run at the same time doesn't change.
- Rendered manifests.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
