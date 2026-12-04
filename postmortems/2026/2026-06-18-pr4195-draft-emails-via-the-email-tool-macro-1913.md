---
pr: 4195
title: "fix(ai): draft emails via the email tool (macro-1913)"
date: 2026-06-18
area: "ai"
crates: []
paths:
  - "js/app/packages/service-clients/service-cognition/generated/tools/types.ts"
  - "rust/cloud-storage/email/src/inbound/toolset/send_email.rs"
  - "rust/cloud-storage/prompt/src/tool_usage.rs"
severity: user-facing
source: backfilled
---

# fix(ai): draft emails via the email tool (macro-1913)

[#4195](https://github.com/macro-inc/macro/pull/4195), merged 2026-06-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

macro-1913 — "ai drafts email without using email drafting technology"

When a user asked the AI to draft an email, it would sometimes write the email body as plain text inline in the chat instead of using the `SendEmail` tool (which opens a real, reviewable draft in the email composer).

This is a prompt-engineering fix. Two changes:

1. **`prompt/src/tool_usage.rs`** — Added an explicit `IMPORTANT` rule to the Tool Use section: whenever the user asks to draft, write, compose, send, or reply to an email, the AI MUST use the `SendEmail` tool and NEVER write the email body inline as chat text. Clarified that drafting and sending are the same tool — it always creates a draft for the user to confirm before sending, so it's correct even when the user only wants a draft. Also updated the section `INTENT` summary.

2. **`email/src/inbound/toolset/send_email.rs`** — Strengthened the `SendEmail` tool description so the tool itself signals it must be used for drafting requests, not just sending.

## How it was found

_not recorded_

## Prevention

- `cargo check -p prompt -p email` passes (SQLX_OFFLINE).

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Prior art

_not recorded_
