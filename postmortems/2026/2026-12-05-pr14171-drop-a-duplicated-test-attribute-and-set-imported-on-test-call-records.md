---
pr: 14171
title: "fix(tests): drop a duplicated test attribute and set imported on test call records"
date: 2026-12-05
area: "tests"
crates:
  - "activity"
  - "models_soup"
  - "soup"
  - "scheduled_action"
paths:
  - "crates/activity/src/domain/events/test.rs"
  - "crates/models_soup/src/call_record/test.rs"
  - "crates/scheduled_action/AGENTS.md"
  - "crates/scheduled_action/src/outbound/event_content/routine_event/test.rs"
  - "crates/scheduled_action/src/outbound/event_content/test.rs"
  - "crates/soup/src/domain/service/tests.rs"
severity: ci
source: written
---

# fix(tests): drop a duplicated test attribute and set imported on test call records

[#14171](https://github.com/macro-inc/macro/pull/14171), merged 2026-12-05.

## Symptom

`Main Tests` on main failed in `Cloud Storage / test`: the workspace test build
did not compile, so no Rust tests ran. The conventions check also failed on
`crates/scheduled_action/AGENTS.md` (53 lines, budget 50).

## Root cause

- The event streams PR (#10696) added tests to
  `crates/activity/src/domain/events/test.rs`; its squash merge with main left
  two `#[test]` attributes on one existing test, and `-D warnings` turns
  `duplicate_macro_attributes` into an error.
- `CallRecord` gained the required `imported` field, but four test
  initializers in `models_soup`, `soup` and `scheduled_action` were not
  updated, so `E0063` stopped those crates' test builds.
- A later edit grew the `scheduled_action` guide past the line budget.

## Fix

Remove the extra attribute, set `imported: false` in the four test records,
and trim the guide to 50 lines.

## How it was found

The failing `Main Tests` run after #10696 merged, then reproduced locally with
`cargo test --no-run --workspace --exclude sync_service --tests --all-features`.

## Prevention

None added. PR CI builds the workspace tests only for the crates a PR touches,
so a field added in one crate can break test initializers in crates the PR
doesn't touch, and a merge can produce code neither side had. Main's CI caught
both.

## Prior art

- [#11421](https://github.com/macro-inc/macro/pull/11421): a test missed a new
  argument after a signature change, the same class of break.
