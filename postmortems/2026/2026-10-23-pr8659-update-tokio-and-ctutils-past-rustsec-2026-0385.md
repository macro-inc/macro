---
pr: 8659
title: "fix(deps): update tokio and ctutils past RUSTSEC-2026-0385 and -0386"
date: 2026-10-23
area: "deps"
crates: []
paths:
  - "Cargo.lock"
severity: user-facing
source: enriched
---

# fix(deps): update tokio and ctutils past RUSTSEC-2026-0385 and -0386

[#8659](https://github.com/macro-inc/macro/pull/8659), merged 2026-10-23.

## Symptom

Pull request CI began failing its `cargo-deny` check after two advisories were published.

## Root cause

The resolved dependency versions were `ctutils` 0.4.2 and `tokio` 1.52.3, which the new advisories flagged.

## Fix

Update the Cargo lockfile to `ctutils` 0.4.5 and `tokio` 1.54.1. This resolves the flagged versions through normal dependency resolution.

## How it was found

The advisory failures appeared in pull request CI.

## Prevention

No new regression test added.

## Prior art

None found.
