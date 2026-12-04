---
pr: 7143
title: "fix(agents): compose agent context for project and CRM discussions"
date: 2026-09-28
area: "agents"
crates:
  - "lexical-core"
  - "lexical-service"
  - "web"
paths:
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "packages/lexical-core/tests/agent-context.test.ts"
  - "packages/lexical-core/utils/agent-context.ts"
  - "services/lexical-service/src/endpoints/agent-context.test.ts"
  - "services/lexical-service/src/endpoints/agent-context.ts"
severity: user-facing
source: enriched
---

# fix(agents): compose agent context for project and CRM discussions

[#7143](https://github.com/macro-inc/macro/pull/7143), merged 2026-09-28.

## Symptom

Mentioning an agent in a project or CRM discussion could start a session that never replied. The Lexical context endpoint returned HTTP 500 before the first turn was dispatched.

## Root cause

The shared reply target type and the endpoint schema only accepted channel and document parents.

## Fix

Add initiative, CRM company and CRM contact targets to the Lexical endpoint and `agent-context.ts`. Describe those origins in the composed context prompt. Scope the separate model-search test to the submenu it opens.

## How it was found

The PR body reports the context endpoint failure during agent mentions and a separate deterministic web test failure from duplicate search inputs.

## Prevention

Add project and CRM origin cases to `packages/lexical-core/tests/agent-context.test.ts` and scope the existing model search assertion in `NewChatPage.test.tsx`.

## Prior art

- [#7009](https://github.com/macro-inc/macro/pull/7009): Earlier work supplying the discussion thread and reply target to the agent.
