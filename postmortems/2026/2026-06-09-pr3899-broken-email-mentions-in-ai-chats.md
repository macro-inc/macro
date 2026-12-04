---
pr: 3899
title: "fix(ai): broken email mentions in AI chats"
date: 2026-06-09
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/ai_tools/src/lib.rs"
  - "rust/cloud-storage/ai_tools/src/prompts/all_tools.md"
  - "rust/cloud-storage/ai_tools/src/prompts/base.md"
  - "rust/cloud-storage/ai_tools/src/prompts/mod.rs"
  - "rust/cloud-storage/ai_tools/src/prompts/tool_use.md"
severity: user-facing
source: enriched
---

# fix(ai): broken email mentions in AI chats

[#3899](https://github.com/macro-inc/macro/pull/3899), merged 2026-06-09.

## Symptom

AI chat references to email threads could render as unresolved mentions.

## Root cause

The citation instructions in `ai_tools/src/prompts/base.md` omitted the email mention shape, and tool sessions used a separate full prompt.

## Fix

Document the `email` block name and thread ID payload in `base.md`. Build the tool-enabled prompt from that shared base plus `tool_use.md` in `prompts/mod.rs`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
