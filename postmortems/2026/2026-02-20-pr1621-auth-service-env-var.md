---
pr: 1621
title: "fix: auth service env var"
date: 2026-02-20
area: "repo"
crates: []
paths:
  - ".env-localdev.enc"
severity: user-facing
source: enriched
---

# fix: auth service env var

[#1621](https://github.com/macro-inc/macro/pull/1621), merged 2026-02-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Update the encrypted `AUTHENTICATION_SERVICE_URL` entry in `.env-localdev.enc`. The diff also refreshes the file's encryption metadata.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
