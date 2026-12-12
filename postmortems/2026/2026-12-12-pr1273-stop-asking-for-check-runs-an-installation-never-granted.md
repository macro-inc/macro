---
pr: 1273
title: "fix(github): stop asking for check runs an installation never granted"
date: 2026-12-12
area: "github"
crates:
  - "github_outbound"
paths:
  - "crates/integrations/github/outbound/src/pull_request_metadata.rs"
  - "crates/integrations/github/outbound/src/pull_request_metadata/test.rs"
severity: internal
source: written
---

# fix(github): stop asking for check runs an installation never granted

[#1273](https://github.com/macro-inc/macro-internal/pull/1273).

## Symptom

About 27k WARN logs a day, "failed to fetch GitHub pull request check runs",
each a 403 "Resource not accessible by integration", across many accounts.

## Root cause

The App requests `checks: read`, but GitHub applies a newly requested
permission only after each installation's owner approves it. Every pull request
metadata refresh still asked those installations for check runs and treated the
refusal as an unexpected failure.

## Fix

A 403 with that message marks the repository owner's account as not granting
check runs for 6 hours, in process memory, and logs once at INFO. Refreshes in
that window return no checks without a request; an approval is picked up when
the entry expires.

## How it was found

Production error logs (a steady daily WARN count at one log line).

## Prevention

Unit tests with a mock GitHub: a refused account is asked once across
refreshes, other accounts still are, and an expired entry asks again.

## Prior art

None found: no earlier postmortem or fix mentions check runs or this 403.
