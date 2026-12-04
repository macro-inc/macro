---
pr: 12476
title: "fix(observability): expand cluster alert summaries without a value"
date: 2026-11-30
area: "observability"
crates: []
paths:
  - "infra/k8s/observability/cluster/manifests/prod/grafana/ConfigMap-grafana-alerting.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/Deployment-grafana.yaml"
  - "infra/k8s/observability/cluster/modules/grafana.nix"
severity: internal
source: backfilled
---

# fix(observability): expand cluster alert summaries without a value

[#12476](https://github.com/macro-inc/macro/pull/12476), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

A cluster rule with no series yet (`noDataState` OK) still expands its annotations, without `$values.B`. The new Loki send-share rule's summary called `humanizePercentage` on that nil value, and both Grafana pods logged "Error in expanding template" on the first evaluation after #12471 rolled out.

## Fix

- The "Observability cluster" rules' summaries read `$values.B` only inside a `with` block: the loss counts, the two shares, and the remote-write lag.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
