---
pr: 10394
title: "fix(infra): load the AWS KMS seal plugin OpenBao 2.7 requires"
date: 2026-11-12
area: "infra"
crates: []
paths:
  - "infra/stacks/openbao/AGENTS.md"
  - "infra/stacks/openbao/README.md"
  - "infra/stacks/openbao/index.ts"
  - "infra/stacks/openbao/server-config.ts"
severity: internal
source: backfilled
---

# fix(infra): load the AWS KMS seal plugin OpenBao 2.7 requires

[#10394](https://github.com/macro-inc/macro/pull/10394), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

The first dev deploy of the OpenBao stack crash-looped. Every task exited at startup with `Error configuring seal "awskms": unknown wrapper: awskms`, because OpenBao 2.7 removed the built-in AWS KMS seal. It now ships as an external KMS plugin in openbao/openbao-plugins.

## Fix

At startup the server downloads the `kms-aws` plugin into `plugins/`, next to the Raft `data/` directory on the same EFS access point. It registers the plugin as `kms` type `awskms`, and the existing `seal "awskms"` stanza binds to it by that name. The plugin process inherits the task's environment, so it uses the task role's credentials, and the KMS key policy is unchanged.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
