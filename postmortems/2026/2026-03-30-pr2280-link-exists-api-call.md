---
pr: 2280
title: "fix: link_exists api call"
date: 2026-03-30
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/user/get_user_link_exists.rs"
severity: user-facing
source: enriched
---

# fix: link_exists api call

[#2280](https://github.com/macro-inc/macro/pull/2280), merged 2026-03-30.

## Symptom

The link-exists endpoint could report false even when the account had an identity-provider link.

## Root cause

`get_user_link_exists.rs` required a link's display name to match the email derived from the current user ID, although the provider can hold links under other addresses.

## Fix

`handler` returns whether the queried link list is nonempty. It no longer filters that list by display name.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
