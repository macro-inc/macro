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
source: enriched
---

# fix(agent): preserve the cognition signing-key reference

[#8516](https://github.com/macro-inc/macro/pull/8516), merged 2026-10-22.

## Symptom

The combined development agent and cognition tasks exited during startup.

## Root cause

The config merge let an obsolete inline harness value replace cognition's Secrets Manager reference for the document signer.

## Fix

`consolidate-agent-config.py` preserves cognition's reference and the separate setting used by AI tools. It checks for the required reference before uploading configuration.

## How it was found

_not recorded_

## Prevention

`tooling/scripts/test_consolidate_agent_config.py` covers replacing the obsolete value, aborting when the reference is absent, and keeping credential contents out of output.

## Prior art

None found.
