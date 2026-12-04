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
source: backfilled
---

# fix(search): scope result tags to the viewer

[#4719](https://github.com/macro-inc/macro/pull/4719), merged 2026-07-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Document, email, AI chat, and project search enrichment fetched entity properties with the unfiltered getter, so another user's personal tags applied to a shared entity were serialized into the raw search response (the frontend second-gates rendering against the viewer's own tag sets, so it wasn't visible in-app, but the tag labels were still sent to the client). Switch these paths to the viewer-scoped `get_bulk_entity_properties_values_filtered` — system-property keys plus `Some(viewer)` — exactly like the soup path, so only the caller's own/team tags are returned while system properties (Status/Priority/etc.) stay intact.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
