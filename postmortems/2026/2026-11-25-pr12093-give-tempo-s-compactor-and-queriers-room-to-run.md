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
source: enriched
---

# fix(observability): give Tempo's compactor and queriers room to run

[#12093](https://github.com/macro-inc/macro/pull/12093), merged 2026-11-25.

## Symptom

Tempo compaction repeatedly ran out of memory, leaving blocks unmerged and retention stalled. Querier containers could also run out of memory on large traces.

## Root cause

Both components had 1 GiB limits and compactor work could include up to six million objects per block.

## Fix

Raise compactor and querier memory in the observability cluster configuration and lower the compaction object cap. Add a Grafana rule for stalled compaction.

## How it was found

Repeated container OOM kills and blocklist growth showed that compaction and retention were stalled.

## Prevention

Add the Tempo compaction stalled rule in `infra/k8s/observability/cluster/modules/grafana.nix`.

## Prior art

None found.
