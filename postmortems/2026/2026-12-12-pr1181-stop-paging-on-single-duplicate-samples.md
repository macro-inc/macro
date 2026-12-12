---
pr: 1181
title: "fix(observability): stop paging on single duplicate samples"
date: 2026-12-12
area: "observability"
crates:
  - "observability"
paths:
  - "infra/k8s/observability/cluster/modules/grafana.nix"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/ConfigMap-grafana-alerting.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/Deployment-grafana.yaml"
severity: internal
source: written
---

# fix(observability): stop paging on single duplicate samples

[#1181](https://github.com/macro-inc/macro-internal/pull/1181).

## Symptom

"Mimir discarded samples (new-value-for-timestamp)" and "alloy-ingest failed
to deliver through prometheus.remote_write.local" fired for single duplicate
samples.

## Root cause

Concurrent runs report the same gauge with the same labels, so two samples can
share a millisecond and Mimir refuses one. Mimir stores the rest of the batch,
but Alloy counts the whole batch failed, and both rules alerted on any refusal.

## Fix

Duplicate-timestamp refusals get their own rule that alerts above 100 in ten
minutes, and ingest's remote write is judged by the share of samples in failed
batches (above 10%), like the samplers'.

## How it was found

The alerts, then alloy-ingest's log of the refused samples.

## Prevention

Thresholds checked against the cluster's Mimir: the new share stays below 2%
on the duplicate noise and reaches 78% on the real series-limit episode.

## Prior art

None found.
