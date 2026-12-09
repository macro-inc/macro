---
pr: 13284
title: "fix(computers): leave released computers out of the team's list"
date: 2026-12-03
area: "computers"
crates:
  - "hosted_runtimes"
paths:
  - "crates/hosted_runtimes/AGENTS.md"
  - "crates/hosted_runtimes/src/domain/service.rs"
  - "crates/hosted_runtimes/src/domain/service/test.rs"
  - "crates/hosted_runtimes/src/domain/service/usage.rs"
severity: user-facing
source: enriched
---

# fix(computers): leave released computers out of the team's list

[#13284](https://github.com/macro-inc/macro/pull/13284), merged 2026-12-03.

## Symptom

The team computer list and usage graphs included permanently released computers.

## Root cause

Released rows remained in `Phase::Destroying` and still passed team list and usage selection.

## Fix

Filter that phase from `ComputerService::list` and `usage.rs`. Keep the row so direct status still returns Released.

## How it was found

_not recorded_

## Prevention

`crates/hosted_runtimes/src/domain/service/test.rs` checks that a released item is absent from the list and retains its direct status.

## Prior art

None found.
