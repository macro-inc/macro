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
source: backfilled
---

# fix: support files/folders with the same name during bulk upload

[#150](https://github.com/macro-inc/macro/pull/150), merged 2025-11-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

this fixes a bug where stripping the extension from the name causes the folder hashmap to be keyed incorrectly, passing the unstripped full_name fixes. also make local testing easier

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
