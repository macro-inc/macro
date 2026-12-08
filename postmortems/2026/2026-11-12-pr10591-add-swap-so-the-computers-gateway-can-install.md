---
pr: 10591
title: "fix(infra): add swap so the computers gateway can install WireGuard"
date: 2026-11-12
area: "infra"
crates: []
paths:
  - "infra/stacks/computers-dev-gateway/user-data.sh"
severity: internal
source: enriched
---

# fix(infra): add swap so the computers gateway can install WireGuard

[#10591](https://github.com/macro-inc/macro/pull/10591), merged 2026-11-12.

## Symptom

The development computers gateway booted, but its network interface never started.

## Root cause

First boot package installation exhausted the instance's 512 MiB memory while loading repository metadata.

## Fix

Create and activate a 1 GiB swap file before installing packages in `infra/stacks/computers-dev-gateway/user-data.sh`. Persist the swap entry for later boots.

## How it was found

First-boot logs showed the OOM kill, and rerunning with swap completed installation.

## Prevention

No new regression test added.

## Prior art

- [#10585](https://github.com/macro-inc/macro/pull/10585): Introduced the gateway and its first-boot installation.
