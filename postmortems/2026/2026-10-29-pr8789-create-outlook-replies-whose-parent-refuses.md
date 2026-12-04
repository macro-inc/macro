---
pr: 8789
title: "fix(email): create Outlook replies whose parent refuses createReply"
date: 2026-10-29
area: "email"
crates:
  - "email_api_client"
paths:
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/outlook/drafts.rs"
  - "crates/email_api_client/src/outbound/outlook/drafts/test.rs"
  - "crates/email_api_client/src/outbound/outlook/transport.rs"
severity: user-facing
source: enriched
---

# fix(email): create Outlook replies whose parent refuses createReply

[#8789](https://github.com/macro-inc/macro/pull/8789), merged 2026-10-29.

## Symptom

Some Outlook replies became `INVALID_CONTENT` and could no longer be saved or sent.

## Root cause

`createReply` could return HTTP 400 `ErrorInvalidOperation` for a same-mailbox parent. The adapter classified this as permanent and the draft worker marked the draft invalid.

## Fix

`outlook/drafts.rs` handles that specific failure by creating a standalone draft with the same correlation, revision, and RFC reply headers. `outlook/transport.rs` exposes structured status and code to distinguish the fallback case.

## How it was found

Development logs showed six such refusals for a single parent within an hour.

## Prevention

`crates/email_api_client/src/outbound/outlook/drafts/test.rs` adds fallback coverage for the provider refusal.

## Prior art

None found.
