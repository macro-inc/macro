---
pr: 75
title: "fix(ci): fix params deploy on push"
date: 2025-11-12
area: "ci"
crates: []
paths:
  - ".github/workflows/deploy-web-app-dev-push.yml"
severity: ci
source: enriched
---

# fix(ci): fix params deploy on push

[#75](https://github.com/macro-inc/macro/pull/75), merged 2025-11-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`.github/workflows/deploy-web-app-dev-push.yml` replaces `secrets: inherit` with explicit secret mappings. The push-triggered job passes AWS deployment, infrastructure, and monitoring credentials to the reusable workflow by name.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
