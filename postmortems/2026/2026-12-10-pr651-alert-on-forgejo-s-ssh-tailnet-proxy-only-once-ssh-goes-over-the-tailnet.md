---
pr: 651
title: "fix(observability): alert on Forgejo's SSH tailnet proxy only once SSH goes over the tailnet"
date: 2026-12-10
area: "observability"
crates: []
paths:
  - "infra/k8s/observability/cluster/README.md"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/ConfigMap-grafana-alerting.yaml"
  - "infra/k8s/observability/cluster/manifests/prod/grafana/Deployment-grafana.yaml"
  - "infra/k8s/observability/cluster/modules/forgejo.nix"
  - "postmortems/2026/2026-12-10-pr651-alert-on-forgejo-s-ssh-tailnet-proxy-only-once-ssh-goes-over-the-tailnet.md"
severity: internal
source: written
---

# fix(observability): alert on Forgejo's SSH tailnet proxy only once SSH goes over the tailnet

[#651](https://github.com/macro-inc/macro-internal/pull/651).

## Symptom

From 15:38 UTC on 2026-12-10, the cluster Grafana fired the critical alert "Forgejo SSH tailnet proxy down" every minute and sent it to on-call, although Git over SSH worked through its load balancer.

## Root cause

The Forgejo runners and tailnet change (#210) added the rule unconditionally. It counts the Tailscale proxy's container in the `tailscale` namespace, which doesn't exist until the manually synced `tailscale` application is brought up, so the count was always 0.

## Fix

The rule renders only with `macro.forgejo.ssh.tailnet.enable`, off by default; the tailnet cut-over turns it on together with the DNS switch, as the cluster README says.

## How it was found

A review of the #210 rollout read the Grafana logs and the rendered rules.

## Prevention

An alert for a component that is deployed by hand later is gated on the same switch as the component; the README's cut-over step names the switch.

## Prior art

None found.
