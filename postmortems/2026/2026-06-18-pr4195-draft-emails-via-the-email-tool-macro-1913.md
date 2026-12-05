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
source: enriched
---

# fix(ai): draft emails via the email tool (macro-1913)

[#4195](https://github.com/macro-inc/macro/pull/4195), merged 2026-06-18.

## Symptom

Asked to draft an email, the AI sometimes returned plain text in chat and left the email composer empty.

## Root cause

`prompt/src/tool_usage.rs` had no explicit draft-routing rule, and the `SendEmail` description was framed as composing and immediately sending.

## Fix

The prompt explicitly routes email drafting, composing, sending, and replies to `SendEmail`. `email/src/inbound/toolset/send_email.rs` describes the reviewable draft the tool creates before sending.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
