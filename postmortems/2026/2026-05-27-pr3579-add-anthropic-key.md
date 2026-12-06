---
pr: 3579
title: "fix(mcp): add anthropic key"
date: 2026-05-27
area: "mcp"
crates: []
paths:
  - "infra/stacks/mcp-server/Pulumi.dev.yaml"
  - "infra/stacks/mcp-server/Pulumi.prod.yaml"
  - "infra/stacks/mcp-server/index.ts"
severity: internal
source: enriched
---

# fix(mcp): add anthropic key

[#3579](https://github.com/macro-inc/macro/pull/3579), merged 2026-05-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`infra/stacks/mcp-server/index.ts` resolves the configured provider credential through Secrets Manager and makes it available to the MCP service. The dev and production stack configurations supply the secret reference.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
