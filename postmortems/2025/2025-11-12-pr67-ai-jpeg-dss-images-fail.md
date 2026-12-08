---
pr: 67
title: "fix (ai): jpeg dss images fail"
date: 2025-11-12
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/document_cognition_service/src/service/ai/attachments.rs"
  - "rust/cloud-storage/document_cognition_service/src/service/ai/mod.rs"
  - "rust/cloud-storage/document_cognition_service/src/service/attachment/fetch.rs"
  - "rust/cloud-storage/model/src/document/file_type/mod.rs"
  - "rust/cloud-storage/scribe/src/document/types.rs"
severity: user-facing
source: enriched
---

# fix (ai): jpeg dss images fail

[#67](https://github.com/macro-inc/macro/pull/67), merged 2025-11-12.

## Symptom

JPEG attachments failed in AI requests.

## Root cause

In `model/src/document/file_type/mod.rs`, `FileType::is_image` recognized `Jpg` but omitted the separate `Jpeg` variant. The attachment fetcher selected the image URL branch using that predicate.

## Fix

Add `FileType::Jpeg` to `is_image` so the fetcher returns an image URL for either JPEG extension. Remove the unused AI attachment helper and make the `Debug` implementation in `scribe/src/document/types.rs` report content lengths.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
