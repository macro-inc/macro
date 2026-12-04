---
pr: 5894
title: "fix(agent_harness): simplify Daytona snapshot check"
date: 2026-08-25
area: "agent_harness"
crates:
  - "agent_harness"
paths:
  - "crates/agent_harness/justfile"
severity: user-facing
source: backfilled
---

# fix(agent_harness): simplify Daytona snapshot check

[#5894](https://github.com/macro-inc/macro/pull/5894), merged 2026-08-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- replace the multiline embedded Python that Just parsed as recipe syntax with a compact jq-based snapshot lookup
- keep missing, matching, and mismatched snapshot handling explicit and non-destructive
- preserve support for both Daytona memory field names

## How it was found

_not recorded_

## Prevention

- `just --justfile crates/agent_harness/justfile --list`
- exercised missing snapshot creation with a stub Daytona CLI
- exercised matching `mem` snapshot skip with a stub Daytona CLI
- exercised mismatched `memory` snapshot failure with a stub Daytona CLI
- `git diff --check origin/main...HEAD`

## Prior art

_not recorded_
