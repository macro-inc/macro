---
pr: 657
title: "fix(observability): delete the Forgejo SSH tailnet proxy alert Grafana kept after its rule left provisioning"
date: 2026-12-10
area: "observability"
crates: []
paths:
  - "infra/k8s/observability/cluster/manifests/prod/grafana/ConfigMap-grafana-alerting.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/Deployment-grafana.yaml"
  - "infra/k8s/observability/cluster/modules/forgejo.nix"
  - "infra/k8s/observability/cluster/modules/grafana.nix"
  - "postmortems/2026/2026-12-10-pr657-delete-the-forgejo-ssh-tailnet-proxy-alert-grafana-kept-after-its-rule-left-provisioning.md"
severity: internal
source: written
---

# fix(observability): delete the Forgejo SSH tailnet proxy alert Grafana kept after its rule left provisioning

[#657](https://github.com/macro-inc/macro-internal/pull/657).

## Symptom

After the rule left the rendered provisioning (#651), Grafana kept evaluating "Forgejo SSH tailnet proxy down" and sending it to on-call every minute.

## Root cause

Grafana's file provisioning never removes a rule that disappears from `groups`; it only deletes uids listed in `deleteRules`. #651 dropped the rule without listing it, and the cluster layer had no way to add its own uids to the shared `deleteRules`.

## Fix

The cluster's Grafana module takes `macro.grafana.deleteRuleUids` and appends them to the provisioned `deleteRules`; Forgejo lists `forgejo-ssh-proxy-down` there until the tailnet cut-over enables the rule.

## How it was found

Checking the Grafana logs after #651 rolled out: the rule still logged "Sending alerts to local notifier" each minute.

## Prevention

`deleteRuleUids` documents that a rule dropped from `ruleGroups` keeps firing until listed there; the Forgejo module lists its rule whenever it is not rendered.

## Prior art

#651 (the same alert; gated the rule but didn't delete it).
