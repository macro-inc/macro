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
source: enriched
---

# fix(observability): drop the empty note from the server spans SLO table

[#12467](https://github.com/macro-inc/macro/pull/12467), merged 2026-11-30.

## Symptom

The SLO dashboard's From server spans table claimed to be empty even after span metrics started supplying status codes.

## Root cause

The explanatory copy in `dashboards.nix` still assumed `http_response_status_code` was unavailable.

## Fix

Remove the stale sentence in `dashboards.nix`. Update the generated Grafana config and provisioning checksum.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
