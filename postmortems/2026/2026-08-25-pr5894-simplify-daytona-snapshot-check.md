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
source: enriched
---

# fix(agent_harness): simplify Daytona snapshot check

[#5894](https://github.com/macro-inc/macro/pull/5894), merged 2026-08-25.

## Symptom

Just could not parse the agent harness's snapshot-check recipe.

## Root cause

`ensure-daytona` in `crates/agent_harness/justfile` embedded multiline Python that Just interpreted as recipe syntax.

## Fix

Use jq to find the snapshot and read its CPU, memory, and disk fields, including both memory field names. Create missing snapshots, skip matching ones, and report mismatches without replacing them.

## How it was found

_not recorded_

## Prevention

The PR records manual Just parsing and stub-CLI checks for missing, matching, and mismatched snapshots.

## Prior art

None found.
