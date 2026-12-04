---
pr: 11838
title: "fix(infra): give cloud-storage-service the MCP credentials key"
date: 2026-11-22
area: "infra"
crates: []
paths:
  - "infra/packages/shared/src/ai_tools.ts"
  - "infra/packages/shared/src/index.ts"
  - "infra/stacks/cloud-storage-service/index.ts"
severity: internal
source: backfilled
---

# fix(infra): give cloud-storage-service the MCP credentials key

[#11838](https://github.com/macro-inc/macro/pull/11838), merged 2026-11-22.

## Symptom

_not recorded_

## Root cause

Saving an agent with "Specific apps" returns 503 ("cannot verify MCP app ...: connectors are not configured") on dev, and prod will do the same, because cloud-storage-service never gets the MCP credentials key since the connectors crate moved there.

## Fix

Sets `MCP_CREDENTIALS_KEY_SECRET_NAME` (`mcp-credentials-key-<stack>`) in the service's container environment and adds that secret to its task role's Secrets Manager grant, in one change: the name without the grant makes `connectors_config_from_env` fail startup.

## How it was found

_not recorded_

## Prevention

`tsc --noEmit` and biome clean. `pulumi preview` on `cloud-storage-service/dev` shows the secrets policy gaining `mcp-credentials-key-dev` (the full preview stops at a missing local lambda build artifact, unrelated). Not run on dev: needs the merge and deploy; then the same save should return 200.

## Prior art

_not recorded_
