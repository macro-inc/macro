---
pr: 12348
title: "fix(observability): run the kind smoke test with kind 0.33 on a zoned node"
date: 2026-11-28
area: "observability"
crates: []
paths:
  - "infra/k8s/observability/cluster/scripts/default.nix"
  - "infra/k8s/observability/cluster/scripts/kind-smoke.sh"
severity: internal
source: enriched
---

# fix(observability): run the kind smoke test with kind 0.33 on a zoned node

[#12348](https://github.com/macro-inc/macro/pull/12348), merged 2026-11-28.

## Symptom

The kind smoke test could fail to create its Kubernetes node, then leave zone-spread workloads pending even after bootstrap.

## Root cause

The bundled kind wrote an unsupported kubeadm configuration version for the test node. The node also lacked the topology zone label required by scheduling.

## Fix

`infra/k8s/observability/cluster/scripts/default.nix` uses kind 0.33.0. `kind-smoke.sh` labels the node with a zone before bootstrap so derived metrics and other zone-spread workloads can schedule.

## How it was found

The smoke test exposed the kubeadm incompatibility and pending workloads.

## Prevention

`kind-smoke.sh` now provisions the topology label required by the existing smoke test.

## Prior art

None found.
