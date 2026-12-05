---
pr: 0
title: "fix(scope): summary, as the PR title"
date: YYYY-MM-DD
area: "scope"
crates:
  - "crate_or_package"
paths:
  - "path/to/changed/file.rs"
severity: user-facing
source: written
---

# fix(scope): summary, as the PR title

[#0](https://github.com/macro-inc/macro/pull/0), merged YYYY-MM-DD.

## Symptom

What a user, caller, or CI saw. One to three sentences.

## Root cause

Why it happened, down to the line or assumption that was wrong.

## Fix

What changed and why that addresses the root cause.

## How it was found

Alert, trace, failing test, user report (in general terms), or code reading.

## Prevention

The test, check, or rule added so it cannot come back, or why none was.

## Prior art

Earlier postmortems or PRs the `prior-art` subagent found, one line each, or
"None found."
