---
pr: 6843
title: "fix(agents): show an access error instead of an endless spinner for sessions you cannot open"
date: 2026-09-23
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/AgentSessionPane.tsx"
  - "apps/web/src/features/block-agent/agent-session-provider.tsx"
  - "apps/web/src/features/block-agent/component/Block.tsx"
  - "apps/web/src/features/block-agent/component/session-read-hosts.test.tsx"
  - "apps/web/src/features/block-agent/context/AgentSessionContext.tsx"
  - "apps/web/src/features/block-agent/context/create-agent-session.test.tsx"
  - "apps/web/src/features/block-agent/context/create-agent-session.ts"
  - "apps/web/src/lib/core/agent-session/AgentSession.test.ts"
  - "apps/web/src/lib/core/agent-session/AgentSession.ts"
severity: user-facing
source: enriched
---

# fix(agents): show an access error instead of an endless spinner for sessions you cannot open

[#6843](https://github.com/macro-inc/macro/pull/6843), merged 2026-09-23.

## Symptom

Opening an agent session without access could leave it on a spinner indefinitely.

## Root cause

`create-agent-session.ts` read `resource.latest` after an initial load error, rethrowing outside the pane's error gate and interrupting Suspense.

## Fix

The session accessor returns undefined after a resource error. The fetch path exposes typed access denial, which the pane and block render as an access error.

## How it was found

User reports and HTTP 401 telemetry identified the failure. A component test reproduced the stuck fallback and rejected load.

## Prevention

`apps/web/src/features/block-agent/context/create-agent-session.test.tsx` and `component/session-read-hosts.test.tsx` cover rejected loads and their rendering.

## Prior art

None found.
