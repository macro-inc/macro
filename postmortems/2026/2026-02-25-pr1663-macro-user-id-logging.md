---
pr: 1663
title: "fix: macro user id logging"
date: 2026-02-25
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/macro_user_id/src/user_id.rs"
  - "rust/cloud-storage/macro_user_id/src/user_id/tests.rs"
severity: user-facing
source: enriched
---

# fix: macro user id logging

[#1663](https://github.com/macro-inc/macro/pull/1663), merged 2026-02-25.

## Symptom

Logs printed user IDs using verbose debug representations that made the entries hard to read.

## Root cause

`user_id.rs` derived `Debug` for its ID wrappers, exposing the wrapper structure in debug output.

## Fix

`user_id.rs` implements `Debug` for the wrappers using their stored string values. Log fields formatted with `Debug` now contain a plain ID string.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/macro_user_id/src/user_id/tests.rs` adds `debug_output_is_simple_string` for `MacroUserId` and `MacroUserIdStr`.

## Prior art

None found.
