---
pr: 1227
title: "fix(observability): skip idle pods in the remote write share alerts"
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

# fix(observability): skip idle pods in the remote write share alerts

[#1227](https://github.com/macro-inc/macro-internal/pull/1227).

## Symptom

Right after #1181 deployed, "NaN% of alloy-ingest-...'s metric samples were in
failed writes to Mimir" fired for a pod.

## Root cause

The share rules divide failed by total samples per pod. A pod that sent
nothing in the ten-minute window gives 0/0 = NaN, and Grafana's math threshold
counts NaN as true.

## Fix

The share rules divide by `(total > 0)`, so an idle pod has no series instead
of a NaN.

## How it was found

The alert's summary printed `NaN%`.

## Prevention

A comment by the shared `share` template states the `> 0` guard for every
share rule.

## Prior art

#1181 introduced the ingest share rule; the sampler and Loki share rules had
the same latent 0/0.
