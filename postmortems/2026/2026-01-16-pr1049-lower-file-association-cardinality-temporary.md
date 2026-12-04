---
pr: 1049
title: "fix: lower file association cardinality [TEMPORARY]"
date: 2026-01-16
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/item_filters/src/ast/document.rs"
  - "rust/cloud-storage/item_filters/src/ast/tests.rs"
  - "rust/cloud-storage/model/src/document/file_type/tests.rs"
  - "rust/cloud-storage/model_file_type/src/lib.rs"
severity: user-facing
source: enriched
---

# fix: lower file association cardinality [TEMPORARY]

[#1049](https://github.com/macro-inc/macro/pull/1049), merged 2026-01-16.

## Symptom

File association cursors could hit the load balancer size limit. The reported cursor size was about 16 KB.

## Root cause

Filter cursors expanded associations into individual file types, so large type lists inflated the serialized cursor.

## Fix

Reduce the supported association and extension lists in `model_file_type/src/lib.rs` and remove matching parser branches in `item_filters/src/ast/document.rs`. The PR body reports smaller cursors of about 2–3 KB.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#780](https://github.com/macro-inc/macro/pull/780): Earlier fix to the file-association cursor mechanism.
