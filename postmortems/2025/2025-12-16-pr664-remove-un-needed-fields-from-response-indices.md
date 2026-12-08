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
source: enriched
---

# fix(opensearch_client): remove un-needed fields from response indices

[#664](https://github.com/macro-inc/macro/pull/664), merged 2025-12-16.

## Symptom

Search response deserialization could fail when OpenSearch hits lacked timestamp fields.

## Root cause

The index response structs under `opensearch_client/src/search/` required unused timestamp fields. Some older hits lacked `updated_at_seconds` because the migration skipped records without an original update timestamp.

## Fix

Remove the unused timestamp fields from the chat, document, email, and project index response structs. Hits can deserialize without values for those fields.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
