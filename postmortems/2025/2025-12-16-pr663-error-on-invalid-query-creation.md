---
pr: 663
title: "fix(opensearch_client): error on invalid query creation"
date: 2025-12-16
area: "opensearch_client"
crates: []
paths:
  - "rust/cloud-storage/opensearch_client/src/error.rs"
  - "rust/cloud-storage/opensearch_client/src/search/builder.rs"
  - "rust/cloud-storage/opensearch_client/src/search/builder/test.rs"
severity: user-facing
source: backfilled
---

# fix(opensearch_client): error on invalid query creation

[#663](https://github.com/macro-inc/macro/pull/663), merged 2025-12-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR adds in a new OpensearchClientError `EmptyIdsAndIdsOnly` which means you are trying to build a search request with ids only true while providing no ids.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
