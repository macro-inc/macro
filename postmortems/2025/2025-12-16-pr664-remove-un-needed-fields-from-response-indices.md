---
pr: 664
title: "fix(opensearch_client): remove un-needed fields from response indices"
date: 2025-12-16
area: "opensearch_client"
crates: []
paths:
  - "rust/cloud-storage/opensearch_client/src/search/chats.rs"
  - "rust/cloud-storage/opensearch_client/src/search/documents.rs"
  - "rust/cloud-storage/opensearch_client/src/search/emails.rs"
  - "rust/cloud-storage/opensearch_client/src/search/projects.rs"
severity: user-facing
source: backfilled
---

# fix(opensearch_client): remove un-needed fields from response indices

[#664](https://github.com/macro-inc/macro/pull/664), merged 2025-12-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR removes un-needed fields from the responses of opensearch indices that can cause deserialization errors if not present.

Some items do not have updated_at_seconds for example due to never having updated_at inside of opensearch so they were skipped during the migration scripts.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
