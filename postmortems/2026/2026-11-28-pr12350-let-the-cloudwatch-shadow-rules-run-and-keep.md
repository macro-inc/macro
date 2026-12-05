---
pr: 12350
title: "fix(observability): let the CloudWatch shadow rules run, and keep their errors out of Macro Alerts"
date: 2026-11-28
area: "observability"
crates: []
paths:
  - "infra/k8s/observability/cluster/manifests/prod/grafana/ConfigMap-grafana-alerting.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/Deployment-grafana.yaml"
  - "infra/stacks/observability/nixos/grafana-provisioning/datadog/default.nix"
severity: internal
source: enriched
---

# fix(observability): let the CloudWatch shadow rules run, and keep their errors out of Macro Alerts

[#12350](https://github.com/macro-inc/macro/pull/12350), merged 2026-11-28.

## Symptom

Five monitoring shadow rules failed on every evaluation, and some sent notifications with no value.

## Root cause

Grafana required a statistic even on CloudWatch expression and Metrics Insights queries that did not use it. Shadow rules treated execution errors as alerts.

## Fix

The Grafana provisioning in `datadog/default.nix` sets a statistic on both query models and switches shadow rules to `KeepLast` for execution errors. The generated ConfigMap and deployment checksum are updated.

## How it was found

Rule evaluations returned `query must have either statistic or statistics field`.

## Prevention

No new regression test added.

## Prior art

None found.
