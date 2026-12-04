---
pr: 9649
title: "fix(macrod): report a prompt stopped before delivery as not delivered"
date: 2026-11-05
area: "macrod"
crates:
  - "agent_fold"
  - "agent_runtime_protocol"
  - "coding_agent_worker"
  - "folds"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-agent-fold/generated/types.ts"
  - "crates/agent_runtime_protocol/src/domain/turn.rs"
  - "crates/coding_agent_worker/README.md"
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/test.rs"
  - "crates/folds/agent_fold/src/domain/test/fold.rs"
  - "packages/sdk/generated/agent-fold/index.ts"
severity: user-facing
source: backfilled
---

# fix(macrod): report a prompt stopped before delivery as not delivered

[#9649](https://github.com/macro-inc/macro/pull/9649), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

A Macro prompt sent to a native Herdr session waits while the native agent is mid-turn, for example a turn started by typing in the terminal. If Stop was pressed while the prompt waited, macrod interrupted the native turn, dropped the prompt, and answered `session/prompt` with `cancelled`. Macro then showed the message as sent and the turn as stopped, as if the agent had seen it. The agent never received it.

## Fix

- When Stop drops a waiting prompt, macrod's Herdr adapter now answers with a JSON-RPC error. The error carries a `FailureNotice` of the new kind `prompt_not_delivered`. The fold puts it on the turn, and the web app's existing failure card shows "Message not delivered … Send it again." There is no web code change; the card renders any notice.
- The same applies to a Stop that lands after the wait but before the text is typed in.
- `prompt_wait` spans record `outcome = not_delivered`.
- New `FailureNoticeKind::PromptNotDelivered`, with the fold TypeScript types regenerated (web client and SDK).
- Regression tests:
  - Adapter: a Stop while the prompt waits presses Esc, never types the prompt, and answers with the notice. This test fails on `main`.
  - Fold: the native turn's own `cancelled` end, which arrives first, does not close the prompt's turn, so the notice is what's shown.
- The `README.md` description of the waiting behaviour is updated.

Not covered here: Codex follow-ups during an active native turn are delivered right away by the open native-workspaces PR (#9418). This change covers what remains: Claude sessions, slash commands, and dialogs, which still wait and can still be stopped before delivery.

MACRO-4702

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
