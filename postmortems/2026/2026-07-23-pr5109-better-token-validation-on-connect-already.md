---
pr: 5109
title: "fix(sync): better token validation on connect (already deployed)"
date: 2026-07-23
area: "sync"
crates:
  - "sync-service"
paths:
  - "services/sync-service/src/durable_object.rs"
  - "services/sync-service/tests/permissions.test.ts"
severity: user-facing
source: enriched
---

# fix(sync): better token validation on connect (already deployed)

[#5109](https://github.com/macro-inc/macro/pull/5109), merged 2026-07-23.

## Symptom

The document WebSocket connect path did not enforce the token's document scope.

## Root cause

The connect handler in `durable_object.rs` omitted the document ID access check.

## Fix

Validate `has_document_id_access` before allowing the connection. A token scoped to another document is rejected.

## How it was found

_not recorded_

## Prevention

`services/sync-service/tests/permissions.test.ts` checks for HTTP 401 and no WebSocket when the document scope differs.

## Prior art

None found.
