---
pr: 12093
title: "fix(observability): give Tempo's compactor and queriers room to run"
date: 2026-11-25
area: "observability"
crates: []
paths:
  - "infra/k8s/observability/cluster/README.md"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/ConfigMap-grafana-alerting.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/Deployment-grafana.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/tempo/ConfigMap-tempo-config.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/tempo/Deployment-tempo-compactor.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/tempo/Deployment-tempo-distributor.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/tempo/Deployment-tempo-querier.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/tempo/Deployment-tempo-query-frontend.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/tempo/StatefulSet-tempo-ingester.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/tempo/StatefulSet-tempo-metrics-generator.yaml"
  - "infra/k8s/observability/cluster/modules/backends/tempo.nix"
  - "infra/k8s/observability/cluster/modules/grafana.nix"
severity: internal
source: backfilled
---

# fix(observability): give Tempo's compactor and queriers room to run

[#12093](https://github.com/macro-inc/macro/pull/12093), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

The cluster's Tempo compactor ran at a 1Gi limit and was OOMKilled on every cycle for days, so no block was merged or deleted: the blocklist grew from about 3k to 13k blocks in three days and 7-day retention stopped. The queriers, also at 1Gi, ran out of memory on large traces. Nothing alerted.

## Fix

- Compactor: 1536Mi request / 2560Mi limit (was 256Mi / 1Gi), and `max_compaction_objects` 1M instead of Tempo's 6M, so each compacted block holds fewer traces. Still one replica: the m7g.large nodes have little physical memory above their requests, so the request reserves most of what it may use.
- Queriers: 512Mi / 1536Mi (was 256Mi / 1Gi).
- A Grafana rule in a new "Observability cluster" group, "Tempo compaction stalled": critical without `pages`, so it goes to GoAlert notify when the cluster's compactor compacts no block for two hours.
- The cluster README names the new rule group.

The config checksum rolls every Tempo component once (ingesters one at a time).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
