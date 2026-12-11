---
pr: 863
title: "fix(tests): compile main's tests after the account-manager refusals"
date: 2026-12-11
area: "tests"
crates:
  - "graphql_favorite"
  - "scheduled_action_core"
paths:
  - "crates/graphql/graphql_favorite/src/mutations/test.rs"
  - "crates/ai/routines/scheduled_action/core/src/templates/test.rs"
severity: ci
source: written
---

# fix(tests): compile main's tests after the account-manager refusals

[#863](https://github.com/macro-inc/macro-internal/pull/863).

## Symptom

Main Tests on main failed to compile the workspace tests after #688 merged.

## Root cause

#688 added `account_manager` to `EntityMutationActor`; a favorites test that builds the actor landed on main separately and never saw the field. A routines template test kept an import the merge left unused, which `-Dwarnings` rejects.

## Fix

Set the field to `false` in the favorites test and drop the unused import.

## How it was found

Main Tests run on the merge commit of the next account-manager PR.

## Prevention

None added: PR CI compiles only changed crates' tests, so a struct field added in one PR and an initializer added in another only meet on main. Main Tests caught it.

## Prior art

None found.
