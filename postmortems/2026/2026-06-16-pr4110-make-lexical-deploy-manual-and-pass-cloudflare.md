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
source: backfilled
---

# fix(ci): make lexical deploy manual and pass Cloudflare account

[#4110](https://github.com/macro-inc/macro/pull/4110), merged 2026-06-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- add a single manual lexical service deploy workflow with `environment` input for `dev` or `prod`
- pass Cloudflare account id through the GitHub repo variable `CLOUDFLARE_ACCOUNT_ID`
- keep lexical service Wrangler config free of hardcoded account ids

## How it was found

_not recorded_

## Prevention

- `CLOUDFLARE_ACCOUNT_ID` repo variable is set
- `CLOUDFLARE_ACCOUNT_ID=... bunx wrangler deploy --env dev --dry-run` succeeds locally from `js/lexical-service`
- searched `.github/workflows`; no other workflow calls lexical deploy

## Prior art

_not recorded_
