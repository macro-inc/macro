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
source: backfilled
---

# fix(observability): give every dev service and each local one its own trace budget

[#12228](https://github.com/macro-inc/macro/pull/12228), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Sampling keeps everything dev, CI and local stacks send, up to a budget per service. Services it doesn't name share one budget of 500 spans a second, and local stacks name theirs differently (`pubsub_workers`), so three local services failing in a loop, about 1,050 spans a second, used it up: the traces of unnamed dev services such as `search-freshness-probe` were dropped with them, about a third of all spans.

## Fix

- `policies.nix` names the local stacks' services, each with a budget of 200 spans a second, and the dev services that were missing. A looping local service now loses its own traces only, and the loops store 600 instead of 1,050 spans a second.
- The README says the caps apply to dev and local traces too.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
