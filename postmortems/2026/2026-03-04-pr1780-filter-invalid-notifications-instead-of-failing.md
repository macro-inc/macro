---
pr: 1780
title: "fix(notif): filter invalid notifications instead of failing the whole query"
date: 2026-03-04
area: "notif"
crates: []
paths:
  - "rust/cloud-storage/notification/fixtures/user_notifications_with_invalid.sql"
  - "rust/cloud-storage/notification/src/outbound/repository.rs"
  - "rust/cloud-storage/notification/src/outbound/repository/test.rs"
severity: user-facing
source: enriched
---

# fix(notif): filter invalid notifications instead of failing the whole query

[#1780](https://github.com/macro-inc/macro/pull/1780), merged 2026-03-04.

## Symptom

Fetching a notification list could fail when it contained even one malformed notification.

## Root cause

The PostgreSQL implementation of `get_user_notifications` in `rust/cloud-storage/notification/src/outbound/repository.rs` collected row conversion results as one fallible result. Invalid entity types, IDs, or metadata could abort the whole collection.

## Fix

`get_user_notifications` handles conversion failures per row and attaches the notification ID to the error context. Successfully decoded notifications remain in the result.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/notification/src/outbound/repository/test.rs` covers skipping invalid entity types and metadata with `fixtures/user_notifications_with_invalid.sql`.

## Prior art

None found.
