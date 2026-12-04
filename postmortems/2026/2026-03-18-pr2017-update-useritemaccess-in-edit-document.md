---
pr: 2017
title: "fix: update UserItemAccess in edit_document"
date: 2026-03-18
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/documents/.sqlx/query-2db739bbaa907ce20364049887168f9a47b0e7d1c06d619df37fe7644418c104.json"
  - "rust/cloud-storage/documents/.sqlx/query-37b5168f739c490a3373c65eab35f247a34af0a8e659cbad61cb99e3094e5a60.json"
  - "rust/cloud-storage/documents/.sqlx/query-3a7be99469ed150e0506efa786b672198a6d3419c6bd5548418520cd3e6a8e95.json"
  - "rust/cloud-storage/documents/.sqlx/query-4afa79ca95bdbcebe9d3de7ebb204636419e6cf89e650a8716c40ab2e588aa5b.json"
  - "rust/cloud-storage/documents/.sqlx/query-4c695b011d49ba7d5fce4b309875ed952dc386ac760444d7883c5a76718f15be.json"
  - "rust/cloud-storage/documents/.sqlx/query-54e3755d63a676a7fa70da77321e618032f0130c73eb6b0ae985f07c5c6c448b.json"
  - "rust/cloud-storage/documents/.sqlx/query-7617f808df94ffe77c8195a911ee6b230a21fe9935e099d1310d244248ca253a.json"
  - "rust/cloud-storage/documents/.sqlx/query-79d3bc72e6f424765706f7deea426379ae49cbd70dd122daedd95343618b9ac6.json"
  - "rust/cloud-storage/documents/.sqlx/query-96d853b887f2e6d7aac6b15ddd2b71a8d8900d2ef30047da7ca1a5940503b6d0.json"
  - "rust/cloud-storage/documents/.sqlx/query-b3aeddd507e0efee0e0cecef6eae7503820f0f3302e95a459790c5cb78e5dfb0.json"
  - "rust/cloud-storage/documents/.sqlx/query-e7235d6ad2033a2ff7be0bf57ab042cd71e3b3d0e1f8a9750e55cdda92e70c6f.json"
  - "rust/cloud-storage/documents/fixtures/documents_test_data.sql"
  - "rust/cloud-storage/documents/src/outbound/pg_document_repo/edit.rs"
  - "rust/cloud-storage/documents/src/outbound/pg_document_repo/tests.rs"
severity: user-facing
source: enriched
---

# fix: update UserItemAccess in edit_document

[#2017](https://github.com/macro-inc/macro/pull/2017), merged 2026-03-18.

## Symptom

Document edits that added a channel share could leave active participants without access rows.

## Root cause

`update_share_permission` in the document repository called the channel permission updater without the document ID or a corresponding `UserItemAccess` write.

## Fix

`pg_document_repo/edit.rs` passes the document ID to the channel permission updater and upserts access rows for active participants inside the transaction. The upsert also runs for channels whose share permission already exists.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/documents/src/outbound/pg_document_repo/tests.rs` adds `test_edit_document_channel_share_creates_user_item_access`, backed by channel and membership fixtures.

## Prior art

None found.
