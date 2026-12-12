---
pr: 1151
title: "fix(crm): add the trashed pipelines list to the complete graph test fake"
date: 2026-12-12
area: "crm"
crates:
  - "complete_graph"
  - "static_assets"
paths:
  - "crates/graphql/complete_graph/src/schema/test/crm_record.rs"
  - "static_assets/schema.graphql"
severity: ci
source: written
---

# fix(crm): add the trashed pipelines list to the complete graph test fake

[#1151](https://github.com/macro-inc/macro-internal/pull/1151).

## Symptom

`cargo test -p complete_graph` failed to compile on main: `RecordingPipelines` was missing `trashed`. With that fixed, `sdl_matches_committed_schema_graphql` failed because the generated SDL no longer matched `static_assets/schema.graphql`.

## Root cause

#1113 added `PipelineService::trashed` and updated the fakes in the crates it touched, but not the complete graph's test fake. #490 changed a column's GraphQL description without regenerating the committed schema.

## Fix

Add `trashed` to the fake as `unimplemented!()`, like its other list methods, and regenerate `static_assets/schema.graphql` with the `graphql_schema` binary.

## How it was found

Compiling every crate that depends on `crm_core` while working on another CRM change.

## Prevention

None added. PR CI builds tests only for the crates a PR touches, so a trait method added in one crate meets a fake in an untouched crate only in Main Tests, which also run the SDL check.

## Prior art

- [#863](https://github.com/macro-inc/macro-internal/pull/863): main's tests stopped compiling after a field added in one PR met an initializer from another; same cause, same gap in PR CI.
- [#14171](https://github.com/macro-inc/macro/pull/14171): test-only fixes for code that only Main Tests compile.
