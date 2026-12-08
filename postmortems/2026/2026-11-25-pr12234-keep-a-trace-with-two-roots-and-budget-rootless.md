---
pr: 12234
title: "fix(observability): keep a trace with two roots, and budget rootless ones apart"
date: 2026-11-25
area: "observability"
crates: []
paths:
  - "infra/k8s/observability/cluster/README.md"
  - "infra/k8s/observability/cluster/manifests/prod/alloy-sampler/ConfigMap-alloy-sampler.yaml"
  - "infra/k8s/observability/cluster/modules/sampler/policies.nix"
severity: internal
source: enriched
---

# fix(observability): keep a trace with two roots, and budget rootless ones apart

[#12234](https://github.com/macro-inc/macro/pull/12234), merged 2026-11-25.

## Symptom

The trace sampler could drop traces with roots from two services and fragments whose root had not arrived, even if they contained errors.

## Root cause

The policy required a service marker and excluded any other service's root marker, leaving multi-root traces with no match. Rootless spans had no separate budget.

## Fix

Match rooted traces directly by their root service in `modules/sampler/policies.nix`. Budget rootless fragments independently at half the named service's budget and regenerate the sampler configuration.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#12228](https://github.com/macro-inc/macro/pull/12228): Added per-service budgets to the sampling policy this change adjusts.
