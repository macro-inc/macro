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
source: enriched
---

# fix(infra): load the AWS KMS seal plugin OpenBao 2.7 requires

[#10394](https://github.com/macro-inc/macro/pull/10394), merged 2026-11-12.

## Symptom

The first development OpenBao deployment crash-looped with an unknown AWS KMS seal wrapper error.

## Root cause

OpenBao 2.7 removed the built-in AWS KMS seal, and the stack config still expected it to be available.

## Fix

`infra/stacks/openbao/server-config.ts` downloads and registers the external `kms-aws` plugin under the configured seal name. The download pins the image digest and binary checksum.

## How it was found

The first development deployment logged the unknown wrapper error on startup.

## Prevention

The plugin configuration in `server-config.ts` pins the published artifact and its checksum.

## Prior art

None found.
