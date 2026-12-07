---
pr: 10975
title: "fix(auth): allow Microsoft's sign-in origin in FusionAuth"
date: 2026-11-16
area: "auth"
crates: []
paths:
  - "infra/stacks/fusionauth-instance/origins.ts"
severity: internal
source: enriched
---

# fix(auth): allow Microsoft's sign-in origin in FusionAuth

[#10975](https://github.com/macro-inc/macro/pull/10975), merged 2026-11-16.

## Symptom

Microsoft sign-in could exit with `invalid_origin`.

## Root cause

FusionAuth's shared origin allowlist did not contain Microsoft's login origin.

## Fix

Add Microsoft's sign-in origin in `infra/stacks/fusionauth-instance/origins.ts`. The shared configuration applies the entry to the FusionAuth stacks.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#9139](https://github.com/macro-inc/macro/pull/9139): Added Google's login origin to address the same sign-in failure.
