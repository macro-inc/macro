---
pr: 14488
title: "fix(agents): let agents that never chose follow their machine's permission bypass"
date: 2026-12-07
area: "agents"
crates:
  - "agent_harness"
  - "bots"
  - "macro_db_client"
  - "system_skills"
  - "web"
  - "sdk"
paths:
  - "apps/web/src/features/settings/Agents.test.tsx"
  - "apps/web/src/features/settings/Agents.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/Agents.tsx"
  - "apps/web/src/lib/i18n/locales/en/runtime-sharing.ts"
  - "apps/web/src/lib/queries/agents/agents.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/agent.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/agentAutoAcceptPermissions.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/createAgentRequest.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/createAgentRequestAutoAcceptPermissions.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/patchAgentRequest.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/patchAgentRequestAutoAcceptPermissions.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/updateAgentRequest.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/updateAgentRequestAutoAcceptPermissions.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/ai/cloud_agents/bots/core/src/models.rs"
  - "crates/ai/cloud_agents/bots/inbound/src/toolset/types.rs"
  - "crates/ai/code_mode/system_skills/src/configure_agent.rs"
  - "crates/ai/sessions/agent_harness/core/src/model.rs"
  - "crates/ai/sessions/agent_harness/core/src/model/test.rs"
  - "crates/ai/sessions/agent_harness/core/src/service/lifecycle.rs"
  - "crates/macro_db/macro_db_client/migrations/20261207183914_clear_forced_agent_permission_prompts.sql"
  - "docs/agent-guide/ai-chat.md"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/agents/agent.ts"
  - "postmortems/2026/2026-12-07-pr14488-let-agents-that-never-chose-follow-their-machines-permission-bypass.md"
severity: user-facing
source: written
---

# fix(agents): let agents that never chose follow their machine's permission bypass

[#14488](https://github.com/macro-inc/macro/pull/14488), merged 2026-12-07.

## Symptom

A user turned on their machine's "Don't ask before acting" and their agents on that machine still asked for permission on every tool call.

## Root cause

A session auto-approves only when the machine allows bypass and the agent's choice is `Some(true)` (`resolve_permission_policy`). The agent form always sent a boolean: while the machine required prompts it hid "Always bypass" and saved `false`, a choice nobody made. New agents on a bypass machine also defaulted to "Always prompt". Turning the machine switch on later changed nothing for those agents.

## Fix

The form saves no choice while bypass is unavailable, defaults to bypass on a machine that allows it, and on a machine change starts from the agent's saved choice (or, for a new agent, the new machine's setting). `resolve_permission_policy` treats an unset choice as following the machine's opt-in; only `Some(false)` keeps prompting. A migration clears the forced `false` on machines that still require prompts (behavior-neutral at deploy). Channel conversations now resolve their adopted choice against the machine's current opt-in, not the one pinned at adoption. Readers (SDK `Agent.autoAcceptPermissions`, the agents tool card) show an unset choice as following the machine. Agents already stranded with `false` on a machine that now allows bypass can't be told apart from a real "Always prompt" and need "Always bypass" picked once.

## How it was found

User report; the production read replica showed the machine allowing bypass since after its three agents were saved with `false`.

## Prevention

`resolve_permission_policy` tests now cover the unset choice, and `Agents.test.tsx` asserts a prompt-only machine saves no choice and a bypass machine defaults to bypass; `resolve_adopted` tests cover a conversation pinned while the machine required prompts.

## Prior art

- [#6194](https://github.com/macro-inc/macro/pull/6194): introduced the two-level gate (machine opt-in and agent choice).
- [#8985](https://github.com/macro-inc/macro/pull/8985): marked "Always bypass" suggested without selecting it.
- [#9976](https://github.com/macro-inc/macro/pull/9976) (open): turn on bypass from a permission card; notes the machine switch alone never stops an agent set to ask.
- [#14289](https://github.com/macro-inc/macro/pull/14289) (open): rewords macrod and docs to say bypass needs the agent's choice.
