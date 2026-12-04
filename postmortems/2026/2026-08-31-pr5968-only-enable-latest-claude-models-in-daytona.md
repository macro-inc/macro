---
pr: 5968
title: "fix(agent_harness): only enable latest Claude models in daytona harness"
date: 2026-08-31
area: "agent_harness"
crates:
  - "agent_harness"
paths:
  - "crates/agent_harness/container/opencode.json"
severity: user-facing
source: enriched
---

# fix(agent_harness): only enable latest Claude models in daytona harness

[#5968](https://github.com/macro-inc/macro/pull/5968), merged 2026-08-31.

## Symptom

The Daytona sandbox model picker could expose older or dated versions alongside current Anthropic models.

## Root cause

`crates/agent_harness/container/opencode.json` did not limit the Anthropic model list by ID.

## Fix

`opencode.json` adds a whitelist of the current Opus, Sonnet, and Haiku model IDs. The picker is restricted to those versions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#5900](https://github.com/macro-inc/macro/pull/5900): Earlier change that pinned the sandbox to the Anthropic provider.
