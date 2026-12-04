---
pr: 3249
title: "fix(finalizer): chg policy to allow get object for reading md in bucket"
date: 2026-05-13
area: "finalizer"
crates: []
paths:
  - "infra/stacks/link-sharing/file-storage-bucket.ts"
  - "infra/stacks/link-sharing/index.ts"
severity: internal
source: enriched
---

# fix(finalizer): chg policy to allow get object for reading md in bucket

[#3249](https://github.com/macro-inc/macro/pull/3249), merged 2026-05-13.

## Symptom

Manually uploaded Markdown could not be initialized because the finalizer could not read the uploaded object.

## Root cause

The file storage bucket policy omitted object-read access for the document upload finalizer role.

## Fix

`infra/stacks/link-sharing/index.ts` reads the finalizer role from the cloud-storage stack and passes it to `attachPolicyToBucket`. `file-storage-bucket.ts` grants that role `s3:GetObject` for initialization reads.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1276](https://github.com/macro-inc/macro/pull/1276): Earlier fix for missing permissions on the document storage bucket.
