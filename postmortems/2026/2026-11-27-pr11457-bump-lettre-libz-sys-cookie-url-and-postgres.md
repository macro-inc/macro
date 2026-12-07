---
pr: 11457
title: "fix(deps): bump lettre, libz-sys, cookie, url and postgres-protocol"
date: 2026-11-27
area: "deps"
crates: []
paths:
  - "Cargo.lock"
  - "deny.toml"
severity: user-facing
source: enriched
---

# fix(deps): bump lettre, libz-sys, cookie, url and postgres-protocol

[#11457](https://github.com/macro-inc/macro/pull/11457), merged 2026-11-27.

## Symptom

The daily dependency advisory check kept failing on main.

## Root cause

The lockfile retained dependency releases flagged by the advisory feed, and `deny.toml` had stale or duplicate exceptions.

## Fix

Update the affected mail, compression, cookie, URL and PostgreSQL protocol dependencies in `Cargo.lock`. Clean up stale advisory exceptions and add the documented exception for the unresolved maintenance advisory.

## How it was found

The daily advisory workflow reported repeated failures beginning in late November.

## Prevention

No new regression test added.

## Prior art

None found.
