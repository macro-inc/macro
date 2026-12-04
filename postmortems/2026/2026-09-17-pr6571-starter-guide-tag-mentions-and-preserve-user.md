---
pr: 6571
title: "Fix starter guide tag mentions and preserve user edits on retries"
date: 2026-09-17
area: "unknown"
crates:
  - "document_storage_service"
  - "documents"
  - "properties"
paths:
  - "crates/documents/src/domain.rs"
  - "crates/documents/src/domain/starter.rs"
  - "crates/documents/src/domain/starter/test.rs"
  - "crates/properties/src/domain/model.rs"
  - "crates/properties/src/domain/ports.rs"
  - "crates/properties/src/domain/service.rs"
  - "crates/properties/src/domain/service_impl.rs"
  - "crates/properties/src/domain/service_impl/options.rs"
  - "crates/properties/src/domain/test.rs"
  - "crates/properties/src/outbound/options_test.rs"
  - "crates/properties/src/outbound/properties_pg_repo.rs"
  - "crates/properties/src/outbound/property_option_queries.rs"
  - "docs/AGENT_GUIDE/login.md"
  - "services/document_storage_service/src/api/documents/initialize_starter_docs.rs"
  - "services/document_storage_service/src/api/documents/template/macro_how_to_guide.md"
severity: user-facing
source: enriched
---

# Fix starter guide tag mentions and preserve user edits on retries

[#6571](https://github.com/macro-inc/macro/pull/6571), merged 2026-09-17.

## Symptom

Retrying starter content seeding could overwrite a task's edited priority or leave starter documents partially tagged.

## Root cause

The seeding sequence did not distinguish newly created documents from existing ones when setting properties. Tag creation also needed to converge on one option during a concurrent insert.

## Fix

`documents/src/domain/starter.rs` tracks created and available documents, uses initial properties for priority, and repairs tags on retry. The properties service resolves tag options through the database uniqueness constraint, and the guide waits until its inline tag mention can receive a valid ID.

## How it was found

_not recorded_

## Prevention

`crates/documents/src/domain/starter/test.rs`, `crates/properties/src/domain/test.rs`, and `crates/properties/src/outbound/options_test.rs` cover partial seeding, retry behavior, and concurrent option resolution.

## Prior art

None found.
