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
source: backfilled
---

# fix(observability): run the kind smoke test with kind 0.33 on a zoned node

[#12348](https://github.com/macro-inc/macro/pull/12348), merged 2026-11-28.

## Symptom

_not recorded_

## Root cause

The kind smoke test (`nix run .#kind-smoke`) can't pass as shipped:

- The flake's kind 0.31 can't create the test's v1.37 node, because kubeadm no longer reads the v1beta3 config that kind writes.
- The node has no zone label, so derived-metrics replicas, which spread across zones with `DoNotSchedule`, stay Pending until the test times out.

## Fix

- `cluster/scripts/default.nix`: the smoke app builds kind 0.33.0.
- `cluster/scripts/kind-smoke.sh`: the kind node gets a zone label before bootstrap. A comment names which workloads the label lets schedule, and says the backends stay Pending regardless: their spread needs three zones, and their volumes need gp3. Both are already in `expected_unhealthy`.

With these, the smoke test passes on this branch. Every application syncs the commit, and derived-metrics becomes Healthy.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
