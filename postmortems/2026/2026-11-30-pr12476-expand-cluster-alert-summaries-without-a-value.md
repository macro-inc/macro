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
source: enriched
---

# fix(observability): expand cluster alert summaries without a value

[#12476](https://github.com/macro-inc/macro/pull/12476), merged 2026-11-30.

## Symptom

Grafana logged template expansion errors when a new Loki send-share rule evaluated without time series data.

## Root cause

Cluster alert summaries formatted `$values.B.Value` even when the no-data evaluation did not provide that value.

## Fix

Guard the value with a template `with` block in `modules/grafana.nix` for loss counts, shares and remote-write lag. Regenerate the alert provisioning configuration.

## How it was found

Both Grafana pods reported template expansion errors on the first evaluation after rollout.

## Prevention

No new regression test added.

## Prior art

- [#12471](https://github.com/macro-inc/macro/pull/12471): Rolled out the new rule whose no-data case exposed the error.
