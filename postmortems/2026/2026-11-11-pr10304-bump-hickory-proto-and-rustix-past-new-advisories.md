---
pr: 10304
title: "fix(deps): bump hickory-proto and rustix past new advisories"
date: 2026-11-11
area: "deps"
crates: []
paths:
  - "Cargo.lock"
severity: user-facing
source: enriched
---

# fix(deps): bump hickory-proto and rustix past new advisories

[#10304](https://github.com/macro-inc/macro/pull/10304), merged 2026-11-11.

## Symptom

The dependency advisory check failed on pull requests.

## Root cause

`Cargo.lock` pinned versions of `rustix` and `hickory-proto` affected by newly published advisories.

## Fix

The lockfile updates `rustix` to 1.1.6 and `hickory-proto` to 0.26.3. The existing advisory check can evaluate the patched versions.

## How it was found

The PR body records failures from `cargo deny check advisories`.

## Prevention

No new regression test added.

## Prior art

None found.
