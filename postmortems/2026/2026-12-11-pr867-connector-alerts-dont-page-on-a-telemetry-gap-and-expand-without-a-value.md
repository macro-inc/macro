---
pr: 867
title: "fix(observability): connector alerts don't page on a telemetry gap and expand without a value"
date: 2026-12-11
area: "observability"
crates:
  - "infra"
paths:
  - "infra/k8s/observability/cluster/manifests/prod/grafana/ConfigMap-grafana-alerting.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/ConfigMap-grafana-dashboards-macro-connector.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/Deployment-grafana.yaml"
  - "infra/stacks/observability/nixos/grafana-provisioning/alerting.nix"
  - "infra/stacks/observability/nixos/grafana-provisioning/connector.nix"
severity: internal
source: written
---

# fix(observability): connector alerts don't page on a telemetry gap and expand without a value

[#867](https://github.com/macro-inc/macro-internal/pull/867).

## Symptom

Prod paged "Connector running tasks" below 2 and "No telemetry from the
connector" while ECS ran every connector task healthy. Grafana logged a
template expansion error for connector-oauth-5xx's description.

## Root cause

The running-tasks rule counted tasks from the Alloy sidecar's ECS task
metrics; a deploy whose task definition lost the sidecar sent no telemetry at
all, which the rule read as 0 tasks. The connector rules' descriptions printed
a bare `$values.B.Value`, which is nil while a rule has no series
(noDataState OK), so expansion failed.

## Fix

The running-tasks rule has a point only while some task reports, so a
telemetry gap goes to connector-no-data, now a non-paging prod warning that
says the tasks may be fine. Descriptions print the value inside
`with $values.B` and name the likely cause and the Grafana panel, dashboard or
TraceQL that confirms it. The Metrics dashboard marks tasks starting and
telemetry gaps.

## How it was found

The page itself, then AWS access and log search outside Grafana; the template
error from Grafana's server log.

## Prevention

connector.nix asserts no description uses a bare `$values.B.Value`. Grafana
still has no task count independent of the sidecar: that needs a CloudWatch
datasource for the connect account.

## Prior art

- #12476 fix(observability): expand cluster alert summaries without a value:
  the same nil `$values.B` in the cluster's own rules, fixed with
  `with $values.B`.
