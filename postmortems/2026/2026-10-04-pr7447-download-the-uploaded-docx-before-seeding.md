---
pr: 7447
title: "fix(docx): download the uploaded DOCX before seeding collaboration"
date: 2026-10-04
area: "docx"
crates:
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-storage/util/downloadExportedDocument.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/downloadExportedDocument.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/fetchPresigned.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/fetchPresigned.ts"
severity: user-facing
source: enriched
---

# fix(docx): download the uploaded DOCX before seeding collaboration

[#7447](https://github.com/macro-inc/macro/pull/7447), merged 2026-10-04.

## Symptom

Opening an uploaded DOCX for the first time could fail before the sync session was seeded.

## Root cause

`downloadExportedDocument` requested `arraybuffer`, but `fetchPresigned` indexed the response with that key and the actual method is `arrayBuffer`. A cast masked the mismatch.

## Fix

The storage client uses the correct typed response key. The DOCX seeding helper downloads the bytes from the presigned export URL.

## How it was found

The DOCX session logged a method-not-found TypeError while opening.

## Prevention

`apps/web/src/lib/service-clients/service-storage/util/downloadExportedDocument.test.ts` covers bytes and export/download failures. `fetchPresigned.test.ts` checks supported response bodies and HTTP errors.

## Prior art

- [#7443](https://github.com/macro-inc/macro/pull/7443): preceded the DOCX block reaching the failing seed path.
