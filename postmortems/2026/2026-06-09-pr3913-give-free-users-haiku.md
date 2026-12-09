---
pr: 3913
title: "fix(ai): give free users haiku"
date: 2026-06-09
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/chat/src/inbound/http/extractors.rs"
  - "rust/cloud-storage/document_cognition_service/src/api/structured_completion.rs"
severity: user-facing
source: enriched
---

# fix(ai): give free users haiku

[#3913](https://github.com/macro-inc/macro/pull/3913), merged 2026-06-09.

## Symptom

Free users without attached permissions could be rejected instead of receiving Haiku.

## Root cause

`ChatModelAccess` in `extractors.rs` treated missing permissions as a rejection. `structured_completion.rs` accepted that extractor but took its model from the request.

## Fix

`extractors.rs` resolves free users to Haiku when permissions are absent or empty. `structured_completion.rs` uses the model from `ChatModelAccess` for execution and recording.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/chat/src/inbound/http/extractors.rs` adds tests for model resolution, including `empty_permissions_resolve_to_haiku`.

## Prior art

None found.
