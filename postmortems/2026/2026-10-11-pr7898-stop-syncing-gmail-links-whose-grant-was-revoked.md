---
pr: 7898
title: "fix(email): stop syncing Gmail links whose grant was revoked"
date: 2026-10-11
area: "email"
crates:
  - "authentication_service"
  - "email_service"
paths:
  - "services/authentication_service/src/api/internal/google_access_token.rs"
  - "services/email_service/src/pubsub/backfill/process.rs"
  - "services/email_service/src/pubsub/inbox_sync/process.rs"
  - "services/email_service/src/pubsub/inbox_sync/process/test.rs"
severity: user-facing
source: enriched
---

# fix(email): stop syncing Gmail links whose grant was revoked

[#7898](https://github.com/macro-inc/macro/pull/7898), merged 2026-10-11.

## Symptom

Revoked Gmail grants triggered repeated inbox sync failures and error logs while the mailbox watch remained active.

## Root cause

The token source marked links `needs_reauth`, but the inbox sync and backfill paths continued processing those links.

## Fix

The email workers inspect the link before processing and skip work when reauthentication is required. The authentication token endpoint also handles revoked-grant errors separately from internal errors.

## How it was found

Production logs showed repeated `InvalidGrant` failures, primarily from Gmail push sync.

## Prevention

`email_service/src/pubsub/inbox_sync/process/test.rs` covers handling links that require reauthentication.

## Prior art

None found.
