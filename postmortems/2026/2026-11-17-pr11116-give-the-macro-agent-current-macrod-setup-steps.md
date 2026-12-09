---
pr: 11116
title: "fix(ai-tools): give the Macro agent current macrod setup steps"
date: 2026-11-17
area: "ai-tools"
crates:
  - "ai_tools"
  - "coding_agent_worker"
  - "docs"
  - "marketing"
  - "prompt"
  - "web"
paths:
  - "apps/docs/AI/bring-your-own.mdx"
  - "apps/marketing/src/features/documentation/core/bring-your-own.test.ts"
  - "apps/web/src/features/agent-setup/core/agent-setup-markdown.test.ts"
  - "apps/web/src/features/agent-setup/core/agent-setup-markdown.ts"
  - "apps/web/src/features/channel/Bots/BotAgentSection.tsx"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/ai_tools/src/self_knowledge.rs"
  - "crates/ai_tools/src/self_knowledge/test.rs"
  - "crates/coding_agent_worker/src/tui/platform.rs"
  - "crates/prompt/src/about_macro.rs"
severity: user-facing
source: enriched
---

# fix(ai-tools): give the Macro agent current macrod setup steps

[#11116](https://github.com/macro-inc/macro/pull/11116), merged 2026-11-17.

## Symptom

The in-app agent gave retired webhook instructions when asked how to run a personal agent on a cloud machine.

## Root cause

`SelfKnowledge` directed the agent to an older documentation host, and the fetch returned a cached version of the setup page.

## Fix

Update `ai_tools/src/self_knowledge.rs` and setup links to the current docs host. Include the current MacroD setup steps and expand the cloud setup guide.

## How it was found

A tool trace showed the documentation fetch returning the retired instructions.

## Prevention

`ai_tools/src/self_knowledge/test.rs` checks the current steps and rejects stale links. `agent-setup-markdown.test.ts` and `bring-your-own.test.ts` cover the setup references.

## Prior art

- [#5881](https://github.com/macro-inc/macro/pull/5881): Added the older setup page version returned by the fetch.
