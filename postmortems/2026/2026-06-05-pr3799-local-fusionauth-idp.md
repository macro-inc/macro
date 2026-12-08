---
pr: 3799
title: "fix: local fusionauth idp"
date: 2026-06-05
area: "repo"
crates: []
paths:
  - "infra/stacks/fusionauth-instance/index.ts"
severity: internal
source: enriched
---

# fix: local fusionauth idp

[#3799](https://github.com/macro-inc/macro/pull/3799), merged 2026-06-05.

## Symptom

_not recorded_

## Root cause

The local identity provider registrations in `infra/stacks/fusionauth-instance/index.ts` used a fixed application client ID.

## Fix

Both registrations now read the OAuth client ID from `macroApplication`. They explicitly depend on that application so registration follows its provisioning.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
