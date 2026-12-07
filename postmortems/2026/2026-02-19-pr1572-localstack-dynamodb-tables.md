---
pr: 1572
title: "fix: localstack dynamodb tables"
date: 2026-02-19
area: "repo"
crates: []
paths:
  - "local_stack.just"
severity: user-facing
source: enriched
---

# fix: localstack dynamodb tables

[#1572](https://github.com/macro-inc/macro/pull/1572), merged 2026-02-19.

## Symptom

_not recorded_

## Root cause

`local_stack.just` left AWS CLI pager selection to the environment.

## Fix

`local_stack.just` exports an empty `AWS_PAGER`. AWS CLI commands in the local stack recipes run without opening a pager.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
