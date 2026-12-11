---
pr: 1083
title: "fix(openbao): stabilize prod nodes, standby mode, and active routing"
date: 2026-12-11
area: "openbao"
crates:
  - "infra"
paths:
  - "infra/stacks/monitoring/monitors/openbao.ts"
  - "infra/stacks/monitoring/routing.test.ts"
  - "infra/stacks/openbao/AGENTS.md"
  - "infra/stacks/openbao/Pulumi.prod.yaml"
  - "infra/stacks/openbao/README.md"
  - "infra/stacks/openbao/alarms.ts"
  - "infra/stacks/openbao/server-config.ts"
  - "infra/stacks/openbao/topology.test.ts"
  - "infra/stacks/openbao/vault-prod.test.ts"
  - "infra/stacks/openbao/vault.test.ts"
  - "infra/stacks/openbao/vault.ts"
  - "postmortems/2026/2026-12-11-pr1083-stabilize-prod-nodes-standby-mode-and-active-routing.md"
severity: user-facing
source: written
---

# fix(openbao): stabilize prod nodes, standby mode, and active routing

[#1083](https://github.com/macro-inc/macro-internal/pull/1083).

## Symptom

Production OpenBao provisioner logins (`POST /v1/auth/macro-provisioner/login`)
returned HTTP 500 in ~5 ms continuously, blocking new team password vault setup
and team-owner account deletion.

## Root cause

Three configuration issues compounded during a large namespace backfill (~3,900
namespaces created in 14 minutes):

1. Production nodes ran on 2 GiB `t3.small` instances (`Pulumi.prod.yaml`),
   insufficient for thousands of mounted namespace backends in memory.
2. OpenBao 2.7 enables read-enabled standbys by default
   (`disable_standby_reads = false`). Every namespace/mount commit triggered
   standby namespace/identity re-sync storms (over 1M standby log lines in
   minutes) and caused standbys to reject write and login requests with
   `cannot write to readonly storage` / `invalid request`. Two of three Raft
   voters went down, leaving the cluster without Raft quorum.
3. The NLB target group health check used `/v1/sys/health?standbyok=true`
   (`vault.ts`), keeping the lone leaderless survivor in rotation returning
   HTTP 500, while `monitors/openbao.ts` lacked a quorum-loss or failed-election
   alert.

## Fix

- Bumped `openbao:instanceType` in `infra/stacks/openbao/Pulumi.prod.yaml` from
  `t3.small` to `m6i.large` (8 GiB RAM).
- Added `disable_standby_reads = true` in `renderClusterServerConfig`
  (`infra/stacks/openbao/server-config.ts`).
- Switched the NLB health check in `infra/stacks/openbao/vault.ts` to
  active-only `/v1/sys/health` and lowered the `HealthyHostCount` CloudWatch
  alarm threshold in `infra/stacks/openbao/alarms.ts` from `nodeCount` to `1`.
- Added `openbao-quorum-lost-{dev,prod}` log alerts in
  `infra/stacks/monitoring/monitors/openbao.ts` (paging in prod) on Raft quorum
  loss and failed pre-vote elections.

## How it was found

OpenBao and document-storage-service logs and traces in Datadog showed two of
three Raft peers silent after standby namespace-sync log floods, the surviving
node logging `failed to contact quorum of nodes, stepping down` and repeated
`pre-vote campaign failed` messages, and audit logs returning HTTP 500 on
`auth/macro-provisioner/login`.

## Prevention

Unit tests in `infra/stacks/openbao/{topology,vault,vault-prod}.test.ts` assert
`m6i.large` in prod, `disable_standby_reads = true`, active-only
`/v1/sys/health`, and `HealthyHostCount` threshold `1`.
`infra/stacks/monitoring/routing.test.ts` verifies the paging prod
`openbao-quorum-lost-prod` monitor query and GoAlert routing.

## Prior art

None found.
