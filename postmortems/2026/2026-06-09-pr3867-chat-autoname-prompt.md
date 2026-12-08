---
pr: 3867
title: "fix: chat autoname prompt"
date: 2026-06-09
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/document_cognition_service/src/service/chat_renamer.rs"
severity: user-facing
source: enriched
---

# fix: chat autoname prompt

[#3867](https://github.com/macro-inc/macro/pull/3867), merged 2026-06-09.

## Symptom

_not recorded_

## Root cause

The old `rename_initial_chat` call passed the first chat message directly alongside a short naming instruction.

## Fix

`chat_renamer.rs` uses a dedicated title-only system prompt and wraps the trimmed first message as input data. The prompt specifies a concise title and includes examples.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
