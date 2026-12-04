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
source: backfilled
---

# fix(agents): compose agent context for project and CRM discussions

[#7143](https://github.com/macro-inc/macro/pull/7143), merged 2026-09-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Mentioning an agent in a CRM company or contact discussion started a session that never answered: the harness sends the message parent to the lexical service's `/agent-context` endpoint, whose schema only accepted `channel` and `document`, so it returned a 500 and the first turn was never dispatched. Project (initiative) discussions hit the same rejection. The endpoint and `composeAgentContextPrompt` now accept `initiative`, `crm_company` and `crm_contact`, each with its own origin line, and an endpoint test covers every parent type. The five `lexical-core` failures in `agent-session-mention` and `mediaWrapperImport` also fail on main and are unrelated.

Also included, because it failed deterministically on main and blocked the required web check: `NewChatPage.test.tsx`'s "focuses model search when hovering an agent submenu" (#6638) was written against the single search box that #6971 replaced with two (the page's and the submenu's), so its unscoped `getByRole` threw on the duplicate; it now queries within the submenu that `hoverAgent` returns. The hover-focus behavior itself passes unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/views/NewChatPage.test.tsx`
- `packages/lexical-core/tests/agent-context.test.ts`
- `services/lexical-service/src/endpoints/agent-context.test.ts`

## Prior art

_not recorded_
