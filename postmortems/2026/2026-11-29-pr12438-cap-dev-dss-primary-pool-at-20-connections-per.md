---
pr: 12438
title: "fix(documents): cap dev DSS primary pool at 20 connections per task"
date: 2026-11-29
area: "documents"
crates:
  - "document_storage_service"
paths:
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/src/db_pools.rs"
  - "services/document_storage_service/src/db_pools/test.rs"
severity: user-facing
source: enriched
---

# fix(documents): cap dev DSS primary pool at 20 connections per task

[#12438](https://github.com/macro-inc/macro/pull/12438), merged 2026-11-29.

## Symptom

The shared development database reached hundreds of sessions and ran out of memory while serving document storage tasks.

## Root cause

Each development task allocated a primary pool of 25 to 100 connections, and rolling deployment could temporarily overlap six tasks.

## Fix

In `document_storage_service/src/db_pools.rs`, the development primary pool uses 2 to 20 connections per task. The read pool and separate follow-up lock pool keep their own limits.

## How it was found

Development database metrics showed elevated sessions, exhaustion, and subsequent replication trouble.

## Prevention

`document_storage_service/src/db_pools/test.rs` checks primary and reader limits.

## Prior art

- [#8684](https://github.com/macro-inc/macro/pull/8684): Bounded connections on the same development database's read replica.
