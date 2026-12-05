---
pr: 9565
title: "fix(forms): share forms an agent presents in a channel reply"
date: 2026-11-05
area: "forms"
crates:
  - "docs"
  - "forms"
  - "lexical-core"
  - "models_forms"
  - "web"
paths:
  - "apps/docs/AI/mcp/tools/set-form-access.mdx"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/forms/src/inbound/toolset/set_form_access.rs"
  - "crates/models_forms/src/form.rs"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/forms.md"
  - "packages/lexical-core/tests/channel-mentions.test.ts"
  - "packages/lexical-core/utils/mentions.ts"
severity: user-facing
source: enriched
---

# fix(forms): share forms an agent presents in a channel reply

[#9565](https://github.com/macro-inc/macro/pull/9565), merged 2026-11-05.

## Symptom

Channel members could receive an agent reply with a form card but get access denied opening the form.

## Root cause

Channel mention extraction skipped form view cards in agent activity. The share step therefore never received the form as an item to share.

## Fix

`packages/lexical-core/utils/mentions.ts` extracts forms from agent activity cards, including nested cards. The channel sharing path can grant access for the form presented in the reply.

## How it was found

Production traces showed the share pass found the session but no newly created item.

## Prevention

`packages/lexical-core/tests/channel-mentions.test.ts` covers form mentions in agent activity cards.

## Prior art

- [#9325](https://github.com/macro-inc/macro/pull/9325): Fixed channel access for agent-posted polls.
