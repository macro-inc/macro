---
pr: 1070
title: "fix(search): keep the caller's address off the access lookups' spans"
date: 2026-12-11
area: "search"
crates:
  - "macro_db_client"
paths:
  - "Cargo.lock"
  - "crates/macro_db/macro_db_client/Cargo.toml"
  - "crates/macro_db/macro_db_client/src/item_access/get_accessible_items.rs"
  - "crates/macro_db/macro_db_client/src/item_access/get_accessible_items/test.rs"
  - "crates/macro_db/macro_db_client/src/item_access/validate_accessible_items.rs"
  - "deny.toml"
severity: user-facing
source: written
---

# fix(search): keep the caller's address off the access lookups' spans

[#1070](https://github.com/macro-inc/macro-internal/pull/1070).

## Symptom

Every search access lookup that missed its cache recorded the caller's user id, which embeds their email address, as a field on its span in the trace store.

## Root cause

`#[tracing::instrument]` records every argument it does not skip. The `get_user_accessible_items` span skipped only `db`, and `validate_user_accessible_items` only `db` and `items`, so both recorded `user_id`. The earlier search sweep covered `search_service` but not the `macro_db_client` lookups it calls.

## Fix

Both spans skip `user_id`. No other field changes.

## How it was found

Code reading during the search access-lookup performance work.

## Prevention

`access_lookups_never_record_the_callers_address` in `get_accessible_items/test.rs` runs both lookups, in every item and own-item mode, under a recording subscriber. It fails if a span or event field carries the caller's address, and it fails without either skip. It keeps a second subscriber alive so that other tests' threads cannot switch its spans off.

## Prior art

- [#12727](https://github.com/macro-inc/macro/pull/12727): fixed the same unskipped user ids on search spans, but only in the search crates, not the shared lookups they call.
- [#682](https://github.com/macro-inc/macro/pull/682): added the `rust-auth-span-no-email` lint, scoped to the authentication service. It does not match a bare `user_id` argument.
- [#11163](https://github.com/macro-inc/macro/pull/11163), [#11784](https://github.com/macro-inc/macro/pull/11784): the same fix in email and import spans, each scoped to one crate.
