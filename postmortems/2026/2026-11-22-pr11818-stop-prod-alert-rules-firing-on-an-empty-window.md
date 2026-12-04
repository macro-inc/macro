---
pr: 11818
title: "fix(observability): stop prod alert rules firing on an empty window"
date: 2026-11-22
area: "observability"
crates: []
paths:
  - "docs/runbooks/email-focus.md"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/ConfigMap-grafana-alerting.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/ConfigMap-grafana-dashboards-macro-email-focus.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/Deployment-grafana.yaml"
  - "infra/stacks/observability/nixos/grafana-provisioning/alerting.nix"
  - "infra/stacks/observability/nixos/grafana-provisioning/email-focus.nix"
severity: internal
source: backfilled
---

# fix(observability): stop prod alert rules firing on an empty window

[#11818](https://github.com/macro-inc/macro/pull/11818), merged 2026-11-22.

## Symptom

_not recorded_

## Root cause

Several Email Focus rules page while nothing is wrong:

- The stale-thread rule fires about once an hour and resolves a minute later. Its metric gets one sample an hour. For a moment before the new sample is published, the rule's window holds no datapoints.
- The event-to-classified and backfill-time rules have been firing without a break, because their metrics have no recent samples.
- The classifier and due-date rules go critical on a single failed call in a quiet hour, since one failure out of one call is 100%.

Grafana reduces a window with no datapoints to NaN, not to "no data". A comparison with NaN gives NaN, and Grafana treats NaN as firing, so the rules' `noDataState = OK` never applies. I checked this on a local Grafana 13.0.9 with the rules as provisioned. Over an empty window, every condition on main fires. With this change, every condition stays normal except the one entry that asks to fire on missing data.

Every Prod rule built by `prodRulePairWith` has the same gap. All of them except the Redis evictions rule return NaN over an empty window, so the guard goes in the shared builder.

## Fix

```
before:  C = $B > critical                    NaN > x  -> NaN -> firing
after:   C = is_number($B) && $B > critical   NaN      -> 0   -> normal
         noData = "Alerting":  !is_number($B) || $B > critical   (fires on NaN on purpose)
         floor:                ... && <floor expression over the rule's inputs>
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
