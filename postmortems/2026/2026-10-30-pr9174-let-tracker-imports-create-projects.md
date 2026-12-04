---
pr: 9174
title: "fix(import): let tracker imports create projects"
date: 2026-10-30
area: "import"
crates:
  - "ai_tools"
  - "import"
paths:
  - "Cargo.lock"
  - "crates/ai_tools/Cargo.toml"
  - "crates/ai_tools/src/import_trackers.rs"
  - "crates/import/src/domain/service/tracker_workspace/test.rs"
  - "crates/import/src/domain/service/tracker_workspace/values.rs"
severity: user-facing
source: enriched
---

# fix(import): let tracker imports create projects

[#9174](https://github.com/macro-inc/macro/pull/9174), merged 2026-10-30.

## Symptom

Tracker workspace imports could fail to create projects and their child tasks. Oversized project or task titles also failed validation.

## Root cause

`tracker_workspace/values.rs` derived stable UUIDv5 IDs, but project collaboration surfaces required a random-version UUID. `import_trackers.rs` forwarded tracker titles without applying the target limits.

## Fix

`target_id` keeps stable derived bytes while setting the UUID version to v4. `import_trackers.rs` caps project and document titles at their grapheme limits.

## How it was found

An import of hundreds of issues recorded rejected surface IDs and names, and child tasks failed when parents were absent.

## Prevention

`crates/import/src/domain/service/tracker_workspace/test.rs` adds `target_ids_are_stable_random_uuids`.

## Prior art

- [#7192](https://github.com/macro-inc/macro/pull/7192): Introduced the random-version ID requirement for collaboration surfaces.
