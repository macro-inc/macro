---
pr: 157
title: "fix: rename bulk upload env var"
date: 2025-11-17
area: "repo"
crates: []
paths:
  - "infra/stacks/bulk-upload/index.ts"
  - "infra/stacks/bulk-upload/upload-extractor-lambda-handler.ts"
severity: internal
source: enriched
---

# fix: rename bulk upload env var

[#157](https://github.com/macro-inc/macro/pull/157), merged 2025-11-17.

## Symptom

_not recorded_

## Root cause

The bulk-upload stack and its Lambda handler configuration still declared the authentication environment variable as `DSS_AUTH_KEY`.

## Fix

Use `INTERNAL_API_SECRET_KEY` in `infra/stacks/bulk-upload/index.ts` and match that key in `upload-extractor-lambda-handler.ts`. The value continues to come from the document storage service authentication secret.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
