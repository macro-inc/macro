---
pr: 12175
title: "fix(observability): give the Tempo compactor 4Gi and time to start"
date: 2026-11-25
area: "observability"
crates: []
paths:
  - "infra/k8s/observability/cluster/manifests/prod/tempo/Deployment-tempo-compactor.yaml"
  - "infra/k8s/observability/cluster/modules/backends/tempo.nix"
severity: internal
source: enriched
---

# fix(observability): give the Tempo compactor 4Gi and time to start

[#12175](https://github.com/macro-inc/macro/pull/12175), merged 2026-11-25.

## Symptom

Tempo compaction had not completed since the cluster took over, leaving about 13,000 blocks queued.

## Root cause

The compactor exceeded its memory limit during work. Its ring wait and initial blocklist read could also outlast the liveness grace period.

## Fix

`tempo.nix` requests 4 GiB and allows 6 GiB for the compactor. Its per-component liveness delay rises to 180 seconds, and the generated deployment carries the changes.

## How it was found

Runtime failures showed memory exhaustion and liveness restarts during startup.

## Prevention

No new regression test added.

## Prior art

- [#12093](https://github.com/macro-inc/macro/pull/12093): Earlier Tempo resource increase that left compactor startup and memory pressure unresolved.
