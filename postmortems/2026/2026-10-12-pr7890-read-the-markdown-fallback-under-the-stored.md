---
pr: 7890
title: "fix(search): read the markdown fallback under the stored document owner"
date: 2026-10-12
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/src/process/document/raw_document.rs"
  - "services/search_processing_service/src/process/document/raw_document/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): read the markdown fallback under the stored document owner

[#7890](https://github.com/macro-inc/macro/pull/7890), merged 2026-10-12.

## Symptom

_not recorded_

## Root cause

When `parse_markdown` fails, `update_search_with_sync_document` falls back to `update_search_with_raw_document`, which reads the document from S3. That fallback built the S3 key from `search_extractor_message.user_id`. Sync extractor messages are built with `user_id: String::new()` (`inbound/kafka_consumer/document.rs`), so `Owner::from_principal_str("")` always failed. The fallback could never succeed for sync messages, and every retry failed the same way.

Document storage writes these objects under the document's stored owner, not the editor's id. The fallback already loads that owner (`document_info.owner`), so this change builds both S3 keys from it: the regular version key and the docx-to-pdf converted key. The skip for superseded versions behaves as before.

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- New data-driven test `raw_document_key_is_under_the_stored_owner` covers:
  - an empty `user_id`, with and without a version id
  - a different editor's `user_id`
  - a superseded version, which is skipped
  - the converted-PDF key
- `cargo test -p search_processing_service --bin search_processing_service`: 110 passed.
- `just check`: OK.

Not covered by tests: lexical-service failing to parse is the trigger, and it is separate from this fix. This change only makes the existing raw-content fallback work.


<div><a href="https://cursor.com/agents/bc-ef68644a-b987-5851-a08c-841d4bec97da?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-ef68644a-b987-5851-a08c-841d4bec97da&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
