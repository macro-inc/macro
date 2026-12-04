---
pr: 10591
title: "fix(infra): add swap so the computers gateway can install WireGuard"
date: 2026-11-12
area: "infra"
crates: []
paths:
  - "infra/stacks/computers-dev-gateway/user-data.sh"
severity: internal
source: backfilled
---

# fix(infra): add swap so the computers gateway can install WireGuard

[#10591](https://github.com/macro-inc/macro/pull/10591), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

The first `pulumi up` of the computers gateway (#10585) booted, but on the
t4g.nano (512 MiB) the first-boot `dnf install wireguard-tools nftables` was
killed by the OOM killer while loading repository metadata, so wg0 never came
up. Running the same script by hand with swap enabled succeeded.

## Fix

- `user-data.sh` creates and enables a 1 GiB swap file before the install.
- The user data changes, so the next `pulumi up` replaces the instance
  (`userDataReplaceOnChange`). The interface, Elastic IP and routes are separate
  resources and stay, so the gateway keeps its address.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
