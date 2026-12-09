---
pr: 2432
title: "fix(ai-email): Send HTML body instead of raw markdown when sending emails"
date: 2026-04-20
area: "ai-email"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/tool/email/ChatCompose.tsx"
  - "js/app/packages/service-clients/service-cognition/generated/tools/types.ts"
  - "rust/cloud-storage/email/src/inbound/toolset/send_email.rs"
severity: user-facing
source: enriched
---

# fix(ai-email): Send HTML body instead of raw markdown when sending emails

[#2432](https://github.com/macro-inc/macro/pull/2432), merged 2026-04-20.

## Symptom

Images pasted into AI email compose could arrive as raw `m-image` markup.

## Root cause

The tool composer passed editor markup as `body`, and `send_email.rs` put that field into the outgoing message's plain-text body.

## Fix

In `ChatCompose.tsx`, the tool composer exports the editor through `prepareEmailBody` and supplies the HTML for delivery. `email/src/inbound/toolset/send_email.rs` maps the payload to the outgoing HTML body.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
