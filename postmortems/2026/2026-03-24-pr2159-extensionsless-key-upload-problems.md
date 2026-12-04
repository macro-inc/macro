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
source: enriched
---

# fix: extensionsless key upload problems

[#2159](https://github.com/macro-inc/macro/pull/2159), merged 2026-03-24.

## Symptom

Extensionless PDF uploads did not trigger document text extraction. The search upload Lambda also lacked its document-storage service credential.

## Root cause

`infra/stacks/document-storage-bucket-integrations/index.ts` filtered text-extraction events by the object key's `.pdf` suffix even though new keys omitted extensions. The search upload stack did not inject the service credential.

## Fix

The bucket integration removes the suffix filter and lets the extractor determine file type from the database. `infra/stacks/search-upload/index.ts` supplies the credential from Secrets Manager, and the bucket integration attaches dead-letter queues to both event targets.

## How it was found

_not recorded_

## Prevention

The EventBridge targets in `infra/stacks/document-storage-bucket-integrations/index.ts` send undeliverable search-upload and text-extraction events to dead-letter queues.

## Prior art

- [#2157](https://github.com/macro-inc/macro/pull/2157): Earlier fix providing the document-storage service URL to the same upload Lambda.
