---
pr: 2159
title: "fix: extensionsless key upload problems"
date: 2026-03-24
area: "repo"
crates: []
paths:
  - "infra/bun.lock"
  - "infra/package.json"
  - "infra/stacks/document-storage-bucket-integrations/index.ts"
  - "infra/stacks/search-upload/Pulumi.dev.yaml"
  - "infra/stacks/search-upload/Pulumi.prod.yaml"
  - "infra/stacks/search-upload/index.ts"
  - "infra/stacks/search-upload/search-upload-lambda.ts"
severity: internal
source: backfilled
---

# fix: extensionsless key upload problems

[#2159](https://github.com/macro-inc/macro/pull/2159), merged 2026-03-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- fixes missing dss auth env key
- removes .pdf extension match requirement for document text extractor lambda since we no longer have the extension in the key. this means that the lambda will be triggered more often but it's not really a problem at current scale imo. the lambda already has code for doing db read to get file type so this is a sufficient fix. in a future pr we can get the file type separately as a single upload handler and then provide that info the search lambda/bypass text process lambda for non-pdf files
- also adds a dlq for search upload and text extractor lambdas

deployed this to dev stack already

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
