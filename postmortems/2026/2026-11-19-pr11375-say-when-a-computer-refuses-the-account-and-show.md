---
pr: 11375
title: "fix(computers): say when a computer refuses the account, and show Retry trying"
date: 2026-11-19
area: "computers"
crates:
  - "agent_harness_service"
  - "web"
paths:
  - "apps/web/src/features/settings/browser-test/team-agents/team-agents.browser.e2e.ts"
  - "apps/web/src/features/settings/computers/browser-test/buy-flow.browser.e2e.ts"
  - "apps/web/src/features/settings/computers/browser-test/stubs/claude.ts"
  - "apps/web/src/features/settings/computers/browser-test/stubs/fixture-state.ts"
  - "apps/web/src/features/settings/computers/core/claude-sign-in-failure.test.ts"
  - "apps/web/src/features/settings/computers/core/claude-sign-in-failure.ts"
  - "apps/web/src/features/settings/computers/core/computer-display.test.ts"
  - "apps/web/src/features/settings/computers/core/computer-display.ts"
  - "apps/web/src/features/settings/computers/views/claude-sign-in-dialog.tsx"
  - "apps/web/src/features/settings/computers/views/claude-sign-in-flow.tsx"
  - "apps/web/src/features/settings/computers/views/computer-setup-dialog.tsx"
  - "apps/web/src/features/settings/views/team-agent-claude.tsx"
  - "apps/web/src/lib/i18n/locales/en/computers.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/computer-claude.test.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/computer-claude.ts"
  - "docs/agent-guide/settings.md"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/computers/claude.rs"
  - "services/agent_harness_service/src/computers/claude/test.rs"
severity: user-facing
source: enriched
---

# fix(computers): say when a computer refuses the account, and show Retry trying

[#11375](https://github.com/macro-inc/macro/pull/11375), merged 2026-11-19.

## Symptom

Guided computer setup gave a generic failure when the account was outside the rollout. Retry appeared to do nothing.

## Root cause

The harness returned an undifferentiated 403, and the sign-in flow mapped that refusal and unrelated failures to generic messages.

## Fix

The harness gives rollout denials a distinct code. The client and settings dialog explain rollout and permission failures, and surface the actual result of a retry.

## How it was found

Traces showed the retry did issue another sign-out request, which the runtime refused immediately.

## Prevention

`services/agent_harness_service/src/computers/claude/test.rs` and the computers sign-in failure and browser tests cover the denial and UI response.

## Prior art

None found.
