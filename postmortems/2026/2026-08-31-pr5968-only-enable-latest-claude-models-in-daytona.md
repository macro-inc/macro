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
source: backfilled
---

# fix(agent_harness): only enable latest Claude models in daytona harness

[#5968](https://github.com/macro-inc/macro/pull/5968), merged 2026-08-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Whitelists the Daytona sandbox's opencode config to just the latest Claude model per tier (Opus 5, Sonnet 5, Haiku 4.5), pruning the older/dated duplicates the Anthropic model picker otherwise exposed.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
