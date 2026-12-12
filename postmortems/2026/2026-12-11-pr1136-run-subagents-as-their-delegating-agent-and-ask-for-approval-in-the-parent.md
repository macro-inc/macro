---
pr: 1136
title: "fix(agents): run subagents as their delegating agent and ask for approval in the parent"
date: 2026-12-11
area: "agents"
crates:
  - "agent_session"
  - "agent_code_mode"
  - "agent_harness"
  - "agent_inmem"
  - "agent_prompts"
  - "agent_loop"
  - "soup"
  - "agent_harness_service"
  - "web"
paths:
  - "crates/ai/sessions/agent_session/core/src/subagent_runs.rs"
  - "crates/ai/sessions/agent_session/core/src/subagent_runs/test.rs"
  - "crates/ai/sessions/agent_session/core/src/model.rs"
  - "crates/ai/sessions/agent_session/core/src/model/test.rs"
  - "crates/ai/sessions/agent_session/outbound/src/postgres/subagent_runs.rs"
  - "crates/ai/sessions/agent_session/AGENTS.md"
  - "crates/ai/code_mode/agent_code_mode/core/src/models.rs"
  - "crates/ai/code_mode/agent_code_mode/core/src/service.rs"
  - "crates/ai/code_mode/agent_code_mode/core/src/user.rs"
  - "crates/ai/code_mode/agent_code_mode/core/src/gate.rs"
  - "crates/ai/code_mode/agent_code_mode/core/src/service/test/permissions.rs"
  - "crates/ai/code_mode/agent_code_mode/inbound/src/permission_tools.rs"
  - "crates/ai/sessions/agent_harness/outbound/src/tool_approvals.rs"
  - "crates/ai/sessions/agent_harness/outbound/src/tool_approvals/test.rs"
  - "crates/ai/sessions/agent_inmem/inbound/src/rig_engine.rs"
  - "crates/ai/sessions/agent_prompts/src/subagent.md"
  - "crates/ai/primitives/agent_loop/src/system_prompt.rs"
  - "crates/search/soup/soup/outbound/src/pg_soup_repo/agent_session.rs"
  - "services/agent_harness_service/src/lib.rs"
  - "services/agent_harness_service/src/subagent_key_models.rs"
  - "apps/web/src/lib/service-clients/service-agent-harness/client.ts"
  - "apps/web/src/features/agent-permissions/components/permission-approval-card.tsx"
  - "apps/web/src/features/block-agent/AGENTS.md"
  - "apps/web/src/features/block-agent/agent-session-provider.tsx"
  - "apps/web/src/features/block-agent/component/AgentComposer.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentComposer.tsx"
  - "apps/web/src/features/block-agent/component/PermissionApprovalRequest.tsx"
  - "apps/web/src/features/block-agent/component/SubagentDock.tsx"
  - "apps/web/src/features/block-agent/component/ToolApprovalRequest.tsx"
  - "apps/web/src/features/block-agent/context/AgentSessionContext.tsx"
  - "apps/web/src/features/block-agent/primitives/create-tool-approval-controller.test.ts"
  - "apps/web/src/features/block-agent/primitives/create-tool-approval-controller.ts"
  - "apps/web/src/features/block-agent/primitives/subagent-approval-wait.ts"
  - "apps/web/src/features/block-agent/state/subagent-activity.test.ts"
  - "apps/web/src/features/block-agent/ui/ToolApprovalCard.tsx"
  - "apps/web/src/lib/core/agent-session/session-subagents.ts"
  - "apps/web/src/lib/core/agent-session/subagent-pending-approvals.ts"
  - "apps/web/src/lib/core/component/AI/component/tool/Delegate.tsx"
  - "apps/web/src/lib/i18n/locales/en/agent-permissions-chat.ts"
  - "apps/web/tests/ui/agent-permissions/cards.browser.e2e.ts"
  - "apps/web/tests/ui/agent-permissions/cards.tsx"
  - "apps/web/tests/ui/agent-permissions/fixtures.ts"
  - "docs/architecture/agent-permissions-gate.md"
severity: user-facing
source: written
---

# fix(agents): run subagents as their delegating agent and ask for approval in the parent

[#1136](https://github.com/macro-inc/macro-internal/pull/1136).

## Symptom

With the subagent orchestrator on, an agent's permission policy never applied
to the work it delegated: every subagent run acted as Macro, whose empty
policy allows everything. When a run's program did need an approval, the ask
landed only in the hidden child session, which nobody can open, so the run
waited until it expired.

## Root cause

The harness built `SubagentRunService` with `bot_id::MACRO_NEW_BOT_ID` and
every run opened, prompted, stopped and messaged as that bot; nothing read the
delegating session's agent. The permission gate resolves policy by the
session's `bot_id`, and a delegating session only has the Delegate tools, so
the agent's own policy was never consulted. Holds, owner notifications and
session allows were all keyed by the child session alone.

## Fix

A run's identity is computed in one place from its parent's row
(`ParentSession::run_identity`) and stored on the run, and every later action
uses the run's own `bot_id`. Code mode resolves policy and writes "Allow in
this session" under `AgentSession::conversation_id()` (the parent for a run).
The parent's run list carries each run's pending approvals, the owner's
notification opens the parent, and the parent's list row reads `blocked` while
a run holds one. A tier model an agent's own key can't serve gives way to the
parent's model. The run keeps the persona's instructions; the subagent role is
its own prompt block. The web shows a run's held call as a card in the
parent ("From subagent"), answered on the run, and the dock says the run
is waiting for approval.

## How it was found

Code reading after a report that agent permissions don't hold with subagents.

## Prevention

Tests: runs act as the parent's agent at any depth, live and persisted
(`subagent_runs/test.rs`); a run is gated as its agent and its session allow
covers sibling runs (`service/test/permissions.rs`); a run's hold notifies
under and re-lists the parent (`tool_approvals/test.rs`); a held run's
snapshot lists its approvals; the parent lists as `blocked`
(`pg_soup_repo/agent_session/test.rs`).

## Prior art

- #587 introduced the subagent orchestrator and wired runs to Macro's bot id.
- #983 gave agent teammates no policy: identity decides which policy applies.
