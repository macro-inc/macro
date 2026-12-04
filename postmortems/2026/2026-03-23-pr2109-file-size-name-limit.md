---
pr: 2109
title: "fix: file size name limit"
date: 2026-03-23
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/chat/src/domain/models.rs"
  - "rust/cloud-storage/chat/src/domain/service.rs"
  - "rust/cloud-storage/chat/src/inbound/mod.rs"
  - "rust/cloud-storage/document_storage_service/src/api/projects/create_project.rs"
  - "rust/cloud-storage/document_storage_service/src/api/projects/edit_project.rs"
  - "rust/cloud-storage/documents/src/domain/service.rs"
severity: user-facing
source: enriched
---

# fix: file size name limit

[#2109](https://github.com/macro-inc/macro/pull/2109), merged 2026-03-23.

## Symptom

The backend accepted names longer than the intended limit on file, chat, and project create and edit requests.

## Root cause

The chat and document domain services and the project handlers had no character-count guard on the supplied names.

## Fix

`chat/src/domain/service.rs`, `documents/src/domain/service.rs`, and the project handlers under `document_storage_service/src/api/projects/` reject names over 100 characters. `chat/src/inbound/mod.rs` maps the new chat error to HTTP 400.

## How it was found

_not recorded_

## Prevention

The create and rename paths in the chat and document domain services plus the project handlers enforce the same character limit.

## Prior art

None found.
