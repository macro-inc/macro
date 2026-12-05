---
pr: 5311
title: "Fix GraphQL subscription loader context"
date: 2026-07-30
area: "unknown"
crates:
  - "document_storage_service"
paths:
  - "services/document_storage_service/src/api/graphql_soup.rs"
severity: user-facing
source: enriched
---

# Fix GraphQL subscription loader context

[#5311](https://github.com/macro-inc/macro/pull/5311), merged 2026-07-30.

## Symptom

_not recorded_

## Root cause

The WebSocket and HTTP GraphQL paths populated their request contexts separately, with different data.

## Fix

In `document_storage_service/src/api/graphql_soup.rs`, subscription setup uses the acting user and installs context through the shared insertion helper. The regular request path uses the same context wiring.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
