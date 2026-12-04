---
pr: 4719
title: "fix(search): scope result tags to the viewer"
date: 2026-07-10
area: "search"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/search_service/Cargo.toml"
  - "rust/cloud-storage/search_service/src/api/search/chat.rs"
  - "rust/cloud-storage/search_service/src/api/search/document.rs"
  - "rust/cloud-storage/search_service/src/api/search/email.rs"
  - "rust/cloud-storage/search_service/src/api/search/project.rs"
severity: user-facing
source: enriched
---

# fix(search): scope result tags to the viewer

[#4719](https://github.com/macro-inc/macro/pull/4719), merged 2026-07-10.

## Symptom

Raw search responses for shared entities included other users' personal tags.

## Root cause

Document, email, chat, and project search fetched properties through an unfiltered getter before serializing results.

## Fix

The search enrichment paths use `get_bulk_entity_properties_values_filtered` with the viewer and system property keys. This keeps system properties while scoping tags to the viewer's permitted sets.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
