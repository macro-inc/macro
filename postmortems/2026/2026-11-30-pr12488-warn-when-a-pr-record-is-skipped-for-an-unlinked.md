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
source: enriched
---

# fix(github): warn when a PR record is skipped for an unlinked install

[#12488](https://github.com/macro-inc/macro/pull/12488), merged 2026-11-30.

## Symptom

A linked task could open a pull request only externally, while the production logs gave no visible explanation for the missing in-app record.

## Root cause

`github/src/domain/service/sync.rs` skipped record storage when no team or user was linked to the installation and logged that branch only at trace level.

## Fix

The skip emits a warning with the installation ID, numeric repository ID, and pull request number. Operators can see which unmatched installation caused the missing record.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
