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
source: backfilled
---

# fix(ai-email): Send HTML body instead of raw markdown when sending emails

[#2432](https://github.com/macro-inc/macro/pull/2432), merged 2026-04-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Adds `body_html` field to the `SendEmail` AI tool and makes it the sole body used for sending
- Makes `body` optional (still used by the AI to populate the draft editor with plain text)
- Frontend now calls `prepareEmailBody(editor())` to convert Lexical editor state to proper HTML before sending, matching how the regular email compose works
- Fixes images pasted into the AI email compose appearing as raw `<m-image>` tags in the received email

## How it was found

_not recorded_

## Prevention

- [ ] Open AI chat, have AI draft an email → verify plain text body populates the compose editor
- [ ] Paste an image into the AI email compose, send → verify image renders correctly in Gmail
- [ ] Send a plain text email from AI compose → verify it arrives as proper HTML
- [ ] Edit recipients/subject in AI compose → verify debounced updates still persist

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Prior art

_not recorded_
