---
pr: 20
title: "fix: no chat on too many tokens + old model"
date: 2025-11-10
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/document_cognition_service/src/service/get_chat.rs"
severity: user-facing
source: enriched
---

# fix: no chat on too many tokens + old model

[#20](https://github.com/macro-inc/macro/pull/20), merged 2025-11-10.

## Symptom

Opening an older chat whose token count exceeded all available model context windows failed.

## Root cause

In `document_cognition_service/src/service/get_chat.rs`, `get_chat` propagated the model selection error with `?` when no model fit.

## Fix

Handle selection errors by returning a `ModelSelection` with no available models and no replacement model. That lets `get_chat` return the chat even when selection fails.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
