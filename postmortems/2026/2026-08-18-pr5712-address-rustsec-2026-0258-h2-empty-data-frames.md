---
pr: 5712
title: "fix(deps): address RUSTSEC-2026-0258 (h2 empty DATA frames)"
date: 2026-08-18
area: "deps"
crates: []
paths:
  - "Cargo.lock"
  - "deny.toml"
severity: user-facing
source: enriched
---

# fix(deps): address RUSTSEC-2026-0258 (h2 empty DATA frames)

[#5712](https://github.com/macro-inc/macro/pull/5712), merged 2026-08-18.

## Symptom

The advisory check began failing CI because the lockfile included two flagged h2 versions.

## Root cause

The locked h2 versions were covered by `RUSTSEC-2026-0258`, and the legacy dependency line had no patched release recorded in the PR.

## Fix

The lockfile updates h2 0.4 to 0.4.16. `deny.toml` records an exception with the reason for retaining the AWS client's legacy h2 0.3 dependency.

## How it was found

CI's cargo-deny advisory check reported the dependency versions.

## Prevention

`cargo deny check advisories` passed in the PR's local validation.

## Prior art

None found.
