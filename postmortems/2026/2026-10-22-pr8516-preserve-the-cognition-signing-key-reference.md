---
pr: 8516
title: "fix(agent): preserve the cognition signing-key reference"
date: 2026-10-22
area: "agent"
crates:
  - "agent_harness_service"
paths:
  - "docs/guides/consolidate-agent-services.md"
  - "services/agent_harness_service/AGENTS.md"
  - "tooling/scripts/consolidate-agent-config.py"
  - "tooling/scripts/test_consolidate_agent_config.py"
severity: internal
source: backfilled
---

# fix(agent): preserve the cognition signing-key reference

[#8516](https://github.com/macro-inc/macro/pull/8516), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

The first combined dev tasks exited because cognition passed an obsolete inline harness PEM to Secrets Manager as a secret identifier. Cognition expects a reference under this setting; the AI tool context already uses a separate `_SECRET_NAME` setting for the same signing key.

## Fix

- Preserve cognition's existing CloudFront signing-key reference when merging Doppler settings, without changing the signing key or the separate AI-tool reference.
- Cover replacement of the obsolete inline value and suppression of credential values in the migration regression.
- Document the shared configuration contract and preservation of historical CloudWatch groups during service retirement.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `tooling/scripts/test_consolidate_agent_config.py`

## Prior art

_not recorded_
