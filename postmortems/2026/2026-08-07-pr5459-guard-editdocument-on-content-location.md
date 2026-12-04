---
pr: 5459
title: "fix(documents): guard EditDocument on content location"
date: 2026-08-07
area: "documents"
crates:
  - "documents"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/documents/src/inbound/toolset/edit_document.rs"
  - "crates/documents/src/inbound/toolset/edit_document/test.rs"
severity: user-facing
source: backfilled
---

# fix(documents): guard EditDocument on content location

[#5459](https://github.com/macro-inc/macro/pull/5459), merged 2026-08-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`EditDocument` handed any document id to the editing worker, but the worker only drives documents backed by a Loro doc in sync-service — on a `.py` (or any object-storage) document its initial-sync handshake stalled for 10s and surfaced as an opaque 502. The tool now reads the document's content location after the access check and rejects anything that isn't `sync_service` with an error naming the constraint, so the model gets an actionable answer immediately.

Gating on location rather than file extension also covers markdown that never made it into sync-service; prod has 415 such `unknown` rows (0.4% of markdown, none created in the last 180 days) against 103.8k on `sync_service`, so this doesn't regress working edits.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
