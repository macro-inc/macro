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
source: backfilled
---

# fix(observability): keep a trace with two roots, and budget rootless ones apart

[#12234](https://github.com/macro-inc/macro/pull/12234), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

A policy charges a trace to its root's service by requiring that no span carries another service's root marker. A trace with two parentless spans from two named services satisfied no policy, so it was dropped even with an error in it. A rootless trace that names its service only on a span was dropped the same way. Three local services had no budget of their own.

## Fix

- `policies.nix`: a rooted trace matches its root's service directly; with two roots it can be kept by either. A rootless one is charged to each named service in it, in a separate policy with half the budget, so a service's fragments can't spend what its whole traces need.
- The span's own `service.name` counts for rootless traces, as it already did for excluding them.
- `document_upload_finalizer_local_worker`, `image_proxy_service` and `unfurl_service` get a local budget.
- The README says the caps are sustained rates with a burst, and gives the new load figures (policies cost the samplers 1.5 cores instead of 1.0 at 38,000 spans a second).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
