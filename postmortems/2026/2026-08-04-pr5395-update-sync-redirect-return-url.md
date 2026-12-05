---
pr: 5395
title: "fix(github): update sync redirect return url"
date: 2026-08-04
area: "github"
crates:
  - "github"
paths:
  - "crates/github/src/inbound/github_sync_router/mod.rs"
  - "crates/github/src/inbound/github_sync_router/test.rs"
severity: user-facing
source: enriched
---

# fix(github): update sync redirect return url

[#5395](https://github.com/macro-inc/macro/pull/5395), merged 2026-08-04.

## Symptom

Successful GitHub sync callbacks sent users to the team settings path instead of Connections.

## Root cause

`app_redirect` in `github_sync_router/mod.rs` hard-coded the old settings destination.

## Fix

Build the redirect with `/app/settings/connections`. Keep trimming a trailing slash from the configured app URL.

## How it was found

_not recorded_

## Prevention

`successful_callbacks_redirect_to_the_matching_destination` in `github_sync_router/test.rs` now checks the Connections location.

## Prior art

None found.
