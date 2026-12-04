---
pr: 6981
title: "fix(agent): keep Gemini thought signatures across tool-call steps"
date: 2026-09-25
area: "agent"
crates:
  - "agent"
paths:
  - "crates/agent/src/completion.rs"
  - "crates/agent/src/model/gemini.rs"
  - "crates/agent/src/model/gemini/test.rs"
  - "crates/agent/src/model/mod.rs"
  - "crates/agent/src/model/router.rs"
  - "crates/agent/src/test/test_rig_invariants.rs"
  - "crates/agent/src/test/test_router.rs"
severity: user-facing
source: backfilled
---

# fix(agent): keep Gemini thought signatures across tool-call steps

[#6981](https://github.com/macro-inc/macro/pull/6981), merged 2026-09-25.

## Symptom

Jacob’s in-app Gemini 3.8 Flash session (`CRM update me pls`) died after two CRM tools with:

```
Function call is missing a thought_signature in functionCall parts
… function call default_api:ListCompanies , position 2
```

Gemini 3 requires the opaque `thought_signature` on the first `functionCall` of each step in the current turn. We were sending `google/*` through Gemini’s OpenAI-compatible Chat Completions endpoint. rig’s Chat Completions serializer has no `extra_content.google.thought_signature` field, so the signature from the first tool step was dropped on the follow-up request.

## Root cause

_not recorded_

## Fix

Route `google/*` through rig’s native GenerateContent client, which already copies `ToolCall.signature` onto `functionCall.thought_signature`. Cerebras and Fireworks stay on Chat Completions.

Canary tests pin:

- native Gemini wire keeps the signature
- Chat Completions still drops it (so we don’t silently switch back)

## How it was found

_not recorded_

## Prevention

- [x] `SQLX_OFFLINE=true cargo test -p agent --lib` (112 tests)
- [x] `just check`

Could not reproduce the live Gemini 400 in this environment (no provider keys / product UI for that session). The failing path is the in-process tool loop, not persistence.

Hexagonal boundary: this is agent routing/composition only. No domain authz or persistence policy moved.


<div><a href="https://cursor.com/agents/bc-67dc33e5-b7f1-412d-9664-a5f74add10d3?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-67dc33e5-b7f1-412d-9664-a5f74add10d3&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
