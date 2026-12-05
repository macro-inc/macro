---
pr: 4110
title: "fix(ci): make lexical deploy manual and pass Cloudflare account"
date: 2026-06-16
area: "ci"
crates: []
paths:
  - ".github/workflows/deploy-lexical-service-dev-push.yml"
  - ".github/workflows/deploy-lexical-service.yml"
  - ".github/workflows/release-production.yml"
severity: ci
source: enriched
---

# fix(ci): make lexical deploy manual and pass Cloudflare account

[#4110](https://github.com/macro-inc/macro/pull/4110), merged 2026-06-16.

## Symptom

The Lexical service deployed automatically on main pushes and production releases.

## Root cause

`deploy-lexical-service-dev-push.yml` invoked a callable workflow on main, and `release-production.yml` invoked it during production releases.

## Fix

`.github/workflows/deploy-lexical-service.yml` keeps manual dispatch with an environment input and supplies the Cloudflare account ID from a repository variable. The automatic development and release callers are removed.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4032](https://github.com/macro-inc/macro/pull/4032): Introduced the automatic Lexical deployment workflows removed here.
