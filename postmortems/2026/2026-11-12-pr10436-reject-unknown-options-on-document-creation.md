---
pr: 10436
title: "fix(sdk): reject unknown options on document creation"
date: 2026-11-12
area: "sdk"
crates:
  - "sdk"
paths:
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/src/entities/documents/create.test.ts"
  - "packages/sdk/src/entities/documents/document.ts"
  - "packages/sdk/src/entities/documents/namespace.ts"
  - "packages/sdk/src/utils/options.ts"
severity: user-facing
source: enriched
---

# fix(sdk): reject unknown options on document creation

[#10436](https://github.com/macro-inc/macro/pull/10436), merged 2026-11-12.

## Symptom

An untyped SDK program could pass `content` to `documents.create` and create an empty document without an error.

## Root cause

The create methods ignored unknown object keys at runtime. `content` belongs to upload, while creation reads `markdown`.

## Fix

`packages/sdk/src/utils/options.ts` adds `rejectUnknownOptions`, which reports unknown and accepted keys. The document create and upload entry points call it using maps checked against their option types.

## How it was found

An SDK program passed `content` and reported success even though its created document was empty.

## Prevention

`packages/sdk/src/entities/documents/create.test.ts` verifies that `content` rejects before a request and `markdown` creates the document.

## Prior art

None found.
