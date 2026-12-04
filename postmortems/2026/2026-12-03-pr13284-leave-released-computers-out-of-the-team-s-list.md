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
source: backfilled
---

# fix(computers): leave released computers out of the team's list

[#13284](https://github.com/macro-inc/macro/pull/13284), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A released computer stays in the `destroying` phase for good (its row is kept on purpose), so removed teammates' computers kept appearing in the team's computer lists as Released.

## Fix

- `ComputerService::list` and the usage graphs skip released computers (`Phase::Destroying`); the row and the computer's own status are unchanged.
- A test that a released computer drops out of the list while a running one stays, and still answers Released for itself.
- `crates/hosted_runtimes/AGENTS.md` notes it.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
