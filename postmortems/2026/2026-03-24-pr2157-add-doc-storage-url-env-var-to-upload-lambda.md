---
pr: 2157
title: "fix(search): add doc storage url env var to upload lambda"
date: 2026-03-24
area: "search"
crates: []
paths:
  - "infra/stacks/search-upload/index.ts"
  - "infra/stacks/search-upload/search-upload-lambda.ts"
severity: internal
source: enriched
---

# fix(search): add doc storage url env var to upload lambda

[#2157](https://github.com/macro-inc/macro/pull/2157), merged 2026-03-24.

## Symptom

Some items were missing from development search.

## Root cause

The search upload Lambda configuration omitted `DOCUMENT_STORAGE_SERVICE_URL`.

## Fix

`infra/stacks/search-upload/index.ts` passes the document storage service URL for the current stack. `search-upload-lambda.ts` adds the variable to the Lambda's environment type.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
