---
pr: 1355
title: "fix(search): set status_categories in the content_search test properties"
date: 2026-12-12
area: "search"
crates:
  - "opensearch_client"
paths:
  - "crates/clients/vendors/opensearch_client/tests/content_search/email_operators.rs"
  - "crates/clients/vendors/opensearch_client/tests/content_search/tag_groups.rs"
severity: ci
source: written
---

# fix(search): set status_categories in the content_search test properties

[#1355](https://github.com/macro-inc/macro-internal/pull/1355).

## Symptom

Since 2026-12-11 the Main Tests workflow's `cargo test --no-run --workspace` failed with `error[E0063]: missing field status_categories in initializer of IndexedProperty`, so no workspace Rust tests ran on main.

## Root cause

The task-status work added `status_categories` to `IndexedProperty` and updated the in-crate tests, but not the two struct literals in the `content_search` integration test (`email_operators.rs`, `tag_groups.rs`), which PR CI does not compile.

## Fix

Both initializers set `status_categories: Vec::new()`: they index tag properties, which have no status categories.

## How it was found

The failing `Cloud Storage / test` job in Main Tests on main.

## Prevention

None added: PR CI compiles only changed crates' tests, so a field added in one place and a literal elsewhere only meet on main, where Main Tests caught it.

## Prior art

- [#863](https://github.com/macro-inc/macro-internal/pull/863) (`postmortems/2026/2026-12-11-pr863-compile-main-s-tests-after-the-account-manager-refusals.md`): same class, a struct change left main's tests uncompiled; caught only by Main Tests.
- [#13628](https://github.com/macro-inc/macro/pull/13628) (`postmortems/2026/2026-12-04-pr13628-update-the-tests-that-keep-main-tests-red-on-main.md`): tests left stale on main after a type change.
