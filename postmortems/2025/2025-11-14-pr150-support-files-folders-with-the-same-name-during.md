---
pr: 150
title: "fix: support files/folders with the same name during bulk upload"
date: 2025-11-14
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/document_storage_service/src/main.rs"
  - "rust/cloud-storage/macro_db_client/src/projects/upload_folder/mod.rs"
  - "rust/cloud-storage/model/src/folder.rs"
  - "rust/cloud-storage/target/lambda/upload_extractor_lambda_handler/bootstrap.zip"
  - "rust/cloud-storage/target/lambda/upload_extractor_lambda_trigger/bootstrap.zip"
  - "rust/cloud-storage/upload_extractor_lambda_handler/.env.sample"
  - "rust/cloud-storage/upload_extractor_lambda_handler/event.json"
  - "rust/cloud-storage/upload_extractor_lambda_handler/justfile"
  - "rust/cloud-storage/upload_extractor_lambda_handler/src/main.rs"
  - "rust/cloud-storage/upload_extractor_lambda_trigger/.env.sample"
  - "rust/cloud-storage/upload_extractor_lambda_trigger/justfile"
severity: user-facing
source: enriched
---

# fix: support files/folders with the same name during bulk upload

[#150](https://github.com/macro-inc/macro/pull/150), merged 2025-11-14.

## Symptom

Bulk upload mishandled files and folders whose names matched after stripping the file extension.

## Root cause

`FileSystemNode` in `model/src/folder.rs` built path keys from `FolderItem.name`, which omitted the file extension.

## Fix

Added `FolderItem.full_name` for the original filesystem name. `FileSystemNode` uses that value for path keys, keeping the file and folder distinct.

## How it was found

_not recorded_

## Prevention

Updated folder-upload test fixtures in `macro_db_client/src/projects/upload_folder/mod.rs` to supply the names with extensions.

## Prior art

None found.
