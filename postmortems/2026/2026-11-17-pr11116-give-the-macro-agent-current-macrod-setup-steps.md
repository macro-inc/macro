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
source: backfilled
---

# fix(ai-tools): give the Macro agent current macrod setup steps

[#11116](https://github.com/macro-inc/macro/pull/11116), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Asked how to run Claude Code or Codex in the cloud through macrod, the in-app Macro agent answered with the retired webhook design: a public HTTPS endpoint on port 8790 at `POST /macro-events`, a bot token in a hand-written `macro.toml`, creating a bot under Settings → Bots, and "Bring Your Own Agent is available soon".

The trace shows where that came from. The agent called `SelfKnowledge`, which told it to read `https://docs.macro.com/AI/bring-your-own.md` with WebFetch. WebFetch (Tavily extract) returned a cached copy of that page from August, the version added in #5881. The repo page and the live page are current; `docs.macro.com/*.md` now only redirects to `macro.com/docs`. The about page also listed docs pages that no longer exist.

## Fix

- `SelfKnowledge`'s about page carries the current macrod steps: install, Quickstart, the Herdr presets, pairing with a code at Settings → Machines, and an agent "On your machine" in Settings → Agents. It also covers cloud servers and says macrod dials out, so no public address or tunnel is needed. If a fetched page gives different macrod steps, the about page says to use its own.
- Every docs link on the about page uses `macro.com/docs`, and the quick links drop retired pages. The tool types are regenerated.
- `apps/docs/AI/bring-your-own.mdx`: the agent step uses the form's current labels, the Herdr presets are described (macOS and Linux), a cloud-server section is added, and the duplicated video is removed.
- The agent setup page, the coding-agent bot form, and the macrod terminal link `macro.com/docs`.
- Tests: `crates/ai_tools/src/self_knowledge/test.rs` and `apps/marketing/src/features/documentation/core/bring-your-own.test.ts` pin the current steps and keep the retired details out. There is no eval harness for about-Macro answers, so these deterministic tests cover the two sources the agent reads.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/marketing/src/features/documentation/core/bring-your-own.test.ts`
- `apps/web/src/features/agent-setup/core/agent-setup-markdown.test.ts`

## Prior art

_not recorded_
