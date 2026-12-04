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
source: enriched
---

# fix(github): keep the unreachable-GitHub test's port held

[#10545](https://github.com/macro-inc/macro/pull/10545), merged 2026-11-12.

## Symptom

Two integration tests could fail in parallel. The unreachable remote returned a normal result, and the branch listing skipped the first page.

## Root cause

In `github_oauth_client/test.rs`, the unreachable test released its ephemeral port before using it, allowing another test's mock server to bind it.

## Fix

Keep the listener alive during the test and close each accepted connection. This forces the intended request failure without exposing the port to another test.

## How it was found

_not recorded_

## Prevention

Update the unreachable case in `crates/github/src/outbound/github_oauth_client/test.rs`.

## Prior art

None found.
