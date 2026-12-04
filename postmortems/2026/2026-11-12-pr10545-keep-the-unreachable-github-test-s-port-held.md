---
pr: 10545
title: "fix(github): keep the unreachable-GitHub test's port held"
date: 2026-11-12
area: "github"
crates:
  - "github"
paths:
  - "crates/github/src/outbound/github_oauth_client/test.rs"
severity: user-facing
source: backfilled
---

# fix(github): keep the unreachable-GitHub test's port held

[#10545](https://github.com/macro-inc/macro/pull/10545), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

`token_check_treats_an_unreachable_github_as_unavailable` bound an ephemeral port, freed it, then dialed it. Under parallel tests another test's mock server could bind that port first. The token check then got that server's answer (`Ok(false)`), and the other test lost its first response: `lists_repository_branches_across_pages_and_stops_on_a_short_page` saw only its second page (1 branch, not 101).

## Fix

The unreachable test keeps the port with a listener that hangs up on every connection, so the request still fails as unreachable and no other test can take the port. This fixes both flakes.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
