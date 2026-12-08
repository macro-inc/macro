---
pr: 14596
title: "fix(openbao): give each node interface its pinned address"
date: 2026-12-07
area: "openbao"
crates:
  - "infra"
paths:
  - "infra/stacks/openbao/vault.ts"
  - "infra/stacks/openbao/vault.test.ts"
  - "infra/stacks/openbao/vault-prod.test.ts"
  - "postmortems/2026/2026-12-07-pr14596-give-each-node-interface-its-pinned-address.md"
severity: internal
source: written
---

# fix(openbao): give each node interface its pinned address

[#14596](https://github.com/macro-inc/macro/pull/14596), merged 2026-12-07.

## Symptom

The first dev deploy of the account vault never finished: the three node Auto
Scaling groups waited on their launch hook while every node sat in its setup
script, and the hook timed the instances out and replaced them.

## Root cause

The node network interfaces set `privateIp`. The AWS provider only reads that
attribute back; at creation it sends `privateIps`. AWS assigned free addresses
(`10.89.0.75`, `10.89.1.249`, `10.89.2.156`) instead of the pinned Raft
addresses (`.10`, `.11`, `.12`), and the setup script waits until the pinned
address is up. Later updates planned an in-place `privateIp` change that AWS
cannot apply to a primary address. The unit test checked the input it set, so
it passed.

## Fix

The interfaces pin their address with `privateIps`, and
`replaceOnChanges: ["privateIps"]` turns a different address into a
replacement, which `protect` refuses with an error instead of a silent no-op.
The dev interfaces made before the fix are removed and created again.

## How it was found

CloudTrail showed the nodes attaching their volume and interface and then making
no more calls; describing the interfaces showed the addresses AWS had picked.

## Prevention

Tests assert `privateIps` for dev and prod. A mock test can't catch an input the
real provider ignores: check a new pinned attribute against the deployed
resource on the first deploy.

## Prior art

None found: the accepter race of #14580 in the same deploy is a separate bug.
