---
pr: 10671
title: "fix(computers): pre-select the new agent in Try it and end setup on Create agent"
date: 2026-11-13
area: "computers"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/agents-view/views/AgentsView.test.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "apps/web/src/features/settings/Agents.test.tsx"
  - "apps/web/src/features/settings/Agents.tsx"
  - "apps/web/src/features/settings/agentSettingsState.ts"
  - "apps/web/src/features/settings/computers/browser-test/agent-settings.tsx"
  - "apps/web/src/features/settings/computers/browser-test/buy-flow.browser.e2e.ts"
  - "apps/web/src/features/settings/computers/browser-test/composer.tsx"
  - "apps/web/src/features/settings/computers/browser-test/main.tsx"
  - "apps/web/src/features/settings/computers/browser-test/providers.tsx"
  - "apps/web/src/features/settings/computers/browser-test/stubs/access-requests.ts"
  - "apps/web/src/features/settings/computers/browser-test/stubs/agents.ts"
  - "apps/web/src/features/settings/computers/browser-test/stubs/booking-link-mention.ts"
  - "apps/web/src/features/settings/computers/browser-test/stubs/bots.ts"
  - "apps/web/src/features/settings/computers/browser-test/stubs/claude.ts"
  - "apps/web/src/features/settings/computers/browser-test/stubs/fixture-state.ts"
  - "apps/web/src/features/settings/computers/browser-test/stubs/harnesses.ts"
  - "apps/web/src/features/settings/computers/browser-test/stubs/open-page.ts"
  - "apps/web/src/features/settings/computers/browser-test/stubs/posthog.ts"
  - "apps/web/src/features/settings/computers/browser-test/stubs/query-client.ts"
  - "apps/web/src/features/settings/computers/browser-test/stubs/settings.ts"
  - "apps/web/src/features/settings/computers/browser-test/stubs/split-layout.ts"
  - "apps/web/src/features/settings/computers/browser-test/stubs/teams.ts"
  - "apps/web/src/features/settings/computers/browser-test/stubs/user-context.ts"
  - "apps/web/src/features/settings/computers/browser-test/stubs/user.ts"
  - "apps/web/src/features/settings/computers/browser-test/vite.config.ts"
  - "apps/web/src/features/settings/computers/views/agent-computer-entry.tsx"
  - "apps/web/src/features/settings/computers/views/computer-buy-flow.tsx"
  - "apps/web/src/features/settings/computers/views/computer-setup-dialog.test.tsx"
  - "apps/web/src/features/settings/computers/views/computer-setup-dialog.tsx"
  - "apps/web/src/lib/core/component/UserTooltip.test.tsx"
  - "apps/web/src/lib/i18n/locales/en/computers.ts"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(computers): pre-select the new agent in Try it and end setup on Create agent

[#10671](https://github.com/macro-inc/macro/pull/10671), merged 2026-11-13.

## Symptom

Try it at the end of computer setup could open the composer with the wrong agent, and
repeating Try it for the same agent could have no effect.

## Root cause

The agent roster could still be cached from before the computer provisioned its default
agent. Composer selection also lacked a distinct request identity for repeated or late
selections.

## Fix

`apps/web/src/features/agents-view/views/AgentsView.tsx` passes an agent request into
`NewChatPage.tsx`. The computer setup refetches a missing default agent and uses the
request to select it when available. Its final step also opens the new-agent settings
form with the computer preselected.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/settings/computers/browser-test/buy-flow.browser.e2e.ts` and
`views/computer-setup-dialog.test.tsx` cover the updated setup flow.

## Prior art

None found.
