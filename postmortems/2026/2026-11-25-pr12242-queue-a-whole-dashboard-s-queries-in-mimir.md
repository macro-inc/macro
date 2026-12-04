---
pr: 12242
title: "fix(observability): queue a whole dashboard's queries in Mimir"
date: 2026-11-25
area: "observability"
crates: []
paths:
  - "infra/k8s/observability/cluster/manifests/prod/mimir/ConfigMap-mimir.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/mimir/StatefulSet-mimir.yaml"
  - "infra/k8s/observability/cluster/modules/backends/mimir.nix"
severity: internal
source: enriched
---

# fix(observability): queue a whole dashboard's queries in Mimir

[#12242](https://github.com/macro-inc/macro/pull/12242), merged 2026-11-25.

## Symptom

Opening the agents dashboard could leave most panels displaying HTTP 429 errors.

## Root cause

A dashboard submitted all panel queries at once, and the Mimir scheduler refused requests beyond the 100-part queue limit per pod.

## Fix

`ConfigMap-mimir.yaml` raises `query_scheduler.max_outstanding_requests_per_tenant` to 2,000. The change increases queue capacity while preserving execution concurrency.

## How it was found

One dashboard load sent 43 queries and Mimir refused 38. A local replay checked the new limit with two simultaneous loads.

## Prevention

No new regression test added.

## Prior art

None found.
