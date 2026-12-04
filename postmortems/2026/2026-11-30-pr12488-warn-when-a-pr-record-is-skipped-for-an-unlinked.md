---
pr: 12488
title: "fix(github): warn when a PR record is skipped for an unlinked install"
date: 2026-11-30
area: "github"
crates:
  - "github"
paths:
  - "crates/github/src/domain/service/sync.rs"
severity: user-facing
source: backfilled
---

# fix(github): warn when a PR record is skipped for an unlinked install

[#12488](https://github.com/macro-inc/macro/pull/12488), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A webhook from a GitHub App installation that no Macro team or user is associated with still links the tasks its pull request references, but never stores the pull request record that lets those tasks open it in Macro, so they only link to GitHub. That exit logged at trace and was invisible in production; it now logs a warning with the installation id, the numeric repository id and the pull request number.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
