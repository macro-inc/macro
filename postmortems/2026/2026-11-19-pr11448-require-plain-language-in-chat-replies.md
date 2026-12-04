---
pr: 11448
title: "fix(starter-agent): require plain language in chat replies"
date: 2026-11-19
area: "starter-agent"
crates:
  - "starter-agent"
paths:
  - "packages/starter-agent/AGENT.md"
  - "packages/starter-agent/AGENTS.md"
  - "packages/starter-agent/behavior/capabilities/chat/DESIGN.md"
  - "packages/starter-agent/behavior/capabilities/chat/context.ts"
  - "packages/starter-agent/behavior/capabilities/chat/outgoing.ts"
  - "packages/starter-agent/behavior/capabilities/chat/prompt.ts"
  - "packages/starter-agent/behavior/capabilities/chat/test/outgoing.test.ts"
  - "packages/starter-agent/behavior/index.ts"
severity: user-facing
source: backfilled
---

# fix(starter-agent): require plain language in chat replies

[#11448](https://github.com/macro-inc/macro/pull/11448), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Agent replies could name SDK calls and execution details instead of describing the action in plain language.

## Fix

- Require plain descriptions of actions in the charter and chat reply prompt, including when something fails. Internal tool, function, script and command names belong in the private run log.
- Observe the shared chat port for SDK paths, internal tool names, agent commands and code-mode wording on posts, thread replies and DMs, including callers in calls and background notices.
- Record only fixed warning categories in the chat log. This heuristic is advisory: it does not rewrite or block a reply, and a logging failure cannot prevent delivery. Speech and direct SDK calls outside this port are not inspected.
- Keep the change in the starter template with existing dependencies. Document the advisory and its limits beside chat and in the package agent guide.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/starter-agent/behavior/capabilities/chat/test/outgoing.test.ts`

## Prior art

_not recorded_
