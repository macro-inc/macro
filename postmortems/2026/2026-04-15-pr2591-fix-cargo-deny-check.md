---
pr: 2591
title: "fix(ci): fix cargo-deny check"
date: 2026-04-15
area: "ci"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/deny.toml"
severity: ci
source: enriched
---

# fix(ci): fix cargo-deny check

[#2591](https://github.com/macro-inc/macro/pull/2591), merged 2026-04-15.

## Symptom

The CI dependency advisory check flagged affected `rustls-webpki` versions.

## Root cause

`Cargo.lock` contained an affected 0.103 release and an older 0.101.7 transitive version pinned by the AWS SDK's TLS dependency.

## Fix

`Cargo.lock` updates the 0.103 release to 0.103.12. `deny.toml` adds two advisory exceptions for the pinned 0.101.7 release, for which the PR reports no patch in that version line.

## How it was found

The Cargo Deny CI check flagged the advisories.

## Prevention

No new regression test added.

## Prior art

None found.
