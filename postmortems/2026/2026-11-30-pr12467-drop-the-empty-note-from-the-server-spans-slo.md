---
pr: 12467
title: "fix(observability): drop the empty note from the server spans SLO table"
date: 2026-11-30
area: "observability"
crates: []
paths:
  - "infra/k8s/observability/cluster/manifests/prod/grafana/ConfigMap-grafana-dashboards-macro-slo.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/Deployment-grafana.yaml"
  - "infra/stacks/observability/nixos/grafana-provisioning/slo/dashboards.nix"
severity: internal
source: backfilled
---

# fix(observability): drop the empty note from the server spans SLO table

[#12467](https://github.com/macro-inc/macro/pull/12467), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

Span metrics now carry `http_response_status_code`, so the SLOs dashboard's
server spans table has data, and its description still says it is empty
until they do.

## Fix

- Drop the stale sentence from the `From server spans` table's description.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
