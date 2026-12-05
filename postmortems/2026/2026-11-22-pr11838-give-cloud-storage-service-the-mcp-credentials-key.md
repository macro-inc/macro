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
source: enriched
---

# fix(infra): give cloud-storage-service the MCP credentials key

[#11838](https://github.com/macro-inc/macro/pull/11838), merged 2026-11-22.

## Symptom

Saving an agent with Specific apps returned 503 because connectors were not configured.

## Root cause

The connectors crate moved into cloud storage, but that service's task lacked the MCP credential key reference and permission to read it.

## Fix

`infra/stacks/cloud-storage-service/index.ts` provides the key reference and adds the task-role grant. The shared infrastructure helper supplies the reference consistently.

## How it was found

The failure was reproduced in development by saving a new agent with Specific apps.

## Prevention

No new regression test added.

## Prior art

None found.
