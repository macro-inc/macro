---
pr: 12228
title: "fix(observability): give every dev service and each local one its own trace budget"
date: 2026-11-25
area: "observability"
crates: []
paths:
  - "infra/k8s/observability/cluster/README.md"
  - "infra/k8s/observability/cluster/manifests/prod/alloy-sampler/ConfigMap-alloy-sampler.yaml"
  - "infra/k8s/observability/cluster/modules/sampler/default.nix"
  - "infra/k8s/observability/cluster/modules/sampler/policies.nix"
severity: internal
source: enriched
---

# fix(observability): give every dev service and each local one its own trace budget

[#12228](https://github.com/macro-inc/macro/pull/12228), merged 2026-11-25.

## Symptom

Traces from some dev services were lost when failing local services consumed their shared trace budget.

## Root cause

The sampling policy put unnamed service labels into one 500-spans-per-second bucket. Several local service names shared that bucket with dev services.

## Fix

`policies.nix` names the missing dev services and assigns local services separate 200-spans-per-second budgets. A local service exhausting its cap no longer exhausts the named dev service's budget.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
