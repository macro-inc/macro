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
source: backfilled
---

# fix(observability): let the CloudWatch shadow rules run, and keep their errors out of Macro Alerts

[#12350](https://github.com/macro-inc/macro/pull/12350), merged 2026-11-28.

## Symptom

_not recorded_

## Root cause

Five Datadog shadow rules failed on every evaluation with `query must have either statistic or statistics field`: Grafana's CloudWatch datasource refuses a query without a statistic, even a metric math (`SEARCH`) or Metrics Insights query that never uses it. They were the cache memory rules (warning and critical), RDS proxy connections, and ALB healthy hosts in us-east-1 and us-east-2. Their `execErrState` was `Error`, so three of them notified Macro Alerts with "Value [no value]" right after they were provisioned.

## Fix

- The `cloudwatchMath` and `metricsInsights` query models set `statistic`.
- Shadow rules keep their last state on an execution error (`KeepLast`) instead of alerting: a shadow rule only notifies, and a broken one shows as an error in Grafana's rule health and in the comparison with Datadog. Rules promoted to paging will need their own choice.

The five queries, run as-is against CloudWatch, return what the console shows: cache memory 18.5%, proxy connections 47, healthy hosts at least 1 in both regions.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
