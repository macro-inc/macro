---
pr: 11818
title: "fix(observability): stop prod alert rules firing on an empty window"
date: 2026-11-22
area: "observability"
crates: []
paths:
  - "docs/runbooks/email-focus.md"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/ConfigMap-grafana-alerting.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/ConfigMap-grafana-dashboards-macro-email-focus.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/Deployment-grafana.yaml"
  - "infra/stacks/observability/nixos/grafana-provisioning/alerting.nix"
  - "infra/stacks/observability/nixos/grafana-provisioning/email-focus.nix"
severity: internal
source: enriched
---

# fix(observability): stop prod alert rules firing on an empty window

[#11818](https://github.com/macro-inc/macro/pull/11818), merged 2026-11-22.

## Symptom

Email Focus alerts could fire when a metric window had no samples or when a single quiet-hour call failed.

## Root cause

Grafana reduced an empty window to NaN, which triggered the comparison despite the no-data policy. Error-rate checks lacked a minimum failure count.

## Fix

`alerting.nix` gates comparisons on numeric values. `email-focus.nix` also requires at least two failures for the classifier and due-date alerts.

## How it was found

The provisioned rules were reproduced firing over an empty window in local Grafana.

## Prevention

No new regression test added.

## Prior art

None found.
