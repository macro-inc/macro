---
pr: 14309
title: "fix(cognition): remove the raw OpenAI chat completions proxy"
date: 2026-12-06
area: "cognition"
crates:
  - "agent_harness_service"
  - "web"
paths:
  - "services/agent_harness_service/src/cognition/api.rs"
  - "services/agent_harness_service/src/cognition/api/completions.rs"
  - "services/agent_harness_service/src/cognition/api/completions/test.rs"
  - "services/agent_harness_service/src/cognition/api/test.rs"
  - "apps/web/src/lib/service-clients/service-cognition/client.ts"
  - "apps/web/src/features/tasks-view/filters/ai-task-filter.ts"
  - "apps/web/src/features/tasks-view/filters/ai-task-filter.test.ts"
  - "apps/web/src/features/tasks-view/queries/ai-task-filter-plan.ts"
  - "apps/web/src/features/tasks-view/queries/ai-task-filter-plan.test.ts"
  - "apps/web/src/lib/core/internal/browser-test/task-filter-adapters.tsx"
severity: user-facing
source: written
---

# fix(cognition): remove the raw OpenAI chat completions proxy

[#14309](https://github.com/macro-inc/macro/pull/14309), merged 2026-12-06.

## Symptom

Any signed-in principal could send any OpenAI chat completions body (any model, token count or tools) to `/cognition/chat/completions`. A personal API key or an agent's key counted as signed in. The call went out on Macro's key, unadmitted and unrecorded.

## Root cause

`completions.rs` was a thin proxy, kept for two web features: chat titles and the task filter. It checked only that a user was authenticated. It never called AI admission or the usage recorder, and it passed the caller's body through unchanged.

## Fix

The route is deleted. Both web callers use `/structured-completion`, which admits the user and records the usage, on the free-tier model with no tools.

## How it was found

Code reading during the metered-gateway audit, which lists every paid call path.

## Prevention

A router test pins `/cognition/chat/completions` and `/cognition/v1/chat/completions` to 404. The metered-gateway work (one admitted, recorded path for paid upstream calls, with an ast-grep allowlist) is the broader guard.

## Prior art

- #12935 and #12478: gateway model calls are admitted and recorded in one place; a path that skips admission drifts.
- #12924: a missing usage field must never mean a free call.
- #12923: a proxied call is metered only if its usage is read to the end.
