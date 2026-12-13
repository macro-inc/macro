---
pr: 1342
title: "fix(monitoring): notify harness presence disagreement once, not per harness"
date: 2026-12-12
area: "monitoring"
crates: []
paths:
  - "infra/k8s/observability/cluster/manifests/prod/grafana/ConfigMap-grafana-alerting.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/Deployment-grafana.yaml"
  - "infra/stacks/monitoring/monitors/harness-presence.ts"
  - "infra/stacks/observability/nixos/grafana-provisioning/datadog/MAPPING.md"
  - "infra/stacks/observability/nixos/grafana-provisioning/datadog/harness-presence.nix"
severity: internal
source: written
---

# fix(monitoring): notify harness presence disagreement once, not per harness

[#1342](https://github.com/macro-inc/macro-internal/pull/1342).

## Symptom

On 2026-12-12, from 14:40 to 16:04 UTC, the harness presence shadow rule posted 119 alerts (fired and resolved) for 87 machines, one per harness.

## Root cause

The database slowed down from about 13:30 to 16:30 UTC. agent-harness-service's lease renewals hit their 5-second statement timeout on both replicas (675 timeouts), so the 30-second `harness_runtime_connection` leases lapsed and every live machine read offline. The rule grouped by `harness`, so one shared cause became one alert per machine.

## Fix

Each harness is still judged on its own (more than 5 in 15 minutes). The Datadog monitor notifies once (`notify_by: *`), and the Grafana shadow rule counts the harnesses past the threshold and fires once.

## How it was found

The alert flood, then Datadog logs. The disagreement events spiked only in that window. In 14 days, no harness went past 5 in 15 minutes outside it.

## Prevention

A per-entity rule whose usual cause is shared notifies once, with the entity list a search away.

## Prior art

- #11543 (2026-11-20): gave lease renewals their own connection, so a busy pool no longer lapses leases. A slow database still does.
- #9872 (2026-11-05): a stale socket close marked a live harness offline. That was the first disagreement bug, and the reason this rule exists.
