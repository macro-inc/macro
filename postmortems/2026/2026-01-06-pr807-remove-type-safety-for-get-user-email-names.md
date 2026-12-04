---
pr: 807
title: "fix: remove type safety for get user email names"
date: 2026-01-06
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/user/post_get_names_with_email.rs"
severity: user-facing
source: enriched
---

# fix: remove type safety for get user email names

[#807](https://github.com/macro-inc/macro/pull/807), merged 2026-01-06.

## Symptom

Callers of the user names and email lookup could receive a 502 when request decoding failed.

## Root cause

`post_get_names_with_email.rs` used `Vec<MacroUserIdStr>` in the request type, validating each ID during request decoding.

## Fix

The handler accepts strings and parses each ID with `MacroUserId::parse_from_str`. It lowercases the valid IDs, drops invalid IDs, and returns a bad request when none remain.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
