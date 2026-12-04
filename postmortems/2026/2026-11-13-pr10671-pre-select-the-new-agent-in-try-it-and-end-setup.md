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
source: backfilled
---

# fix(computers): pre-select the new agent in Try it and end setup on Create agent

[#10671](https://github.com/macro-inc/macro/pull/10671), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

**Try it** at the end of the Macro computer setup opened the new-conversation composer, but not with the agent the flow had just configured. That agent is created server-side when the computer first comes up. The agents list was usually cached before then (it stays fresh for five minutes), so the composer's roster lacked it and fell back to the last agent used. A second Try it with the same agent was also ignored. The flow also ended without a way to make another agent on the new computer.

## Fix

- **Try it selects the configured agent.** The setup steps refetch the agents list once when the computer's default agent is missing from it. The composer's roster reads the same list. The Agents view now hands the composer an agent request (agent id plus the page request id), so every Try it selects the agent again, and an agent that arrives late is selected when it does. No timers.
- **The last step is Create agent.** The step bar reads **Buy computer → Configure agent → Bring your AI → Create agent** (phones: **Buy › Agent › Your AI › Create**). The step offers **Done**, **Create an agent on this computer** and **Try it**. Both actions stay, because they answer different questions: try the agent you just set up, or add another one on the same machine. Phones stack them full width with Try it on top.
- **Create an agent on this computer** opens **Settings → Agents** on the **New agent** form with this computer chosen under **Where it runs**. It uses a create request next to the existing edit request in `agentSettingsState.ts`, and the form opens on first render with no flash of the list. When the flow was opened from an agent's own Where it runs, the button reads **Use for this agent** and only closes the dialog, because the editor already selects the new computer.
- **Fixes found on phone screenshots:** the agent editor's Where it runs fieldset widened the form past the screen (a fieldset is min-content wide by default). The New Macro computer line now truncates. "Models load when the computer is turned on." is now a plain status line that wraps instead of spilling out of a fixed-height field.
- **Browser fixture** (`settings/computers/browser-test`): after Try it it renders the real composer, and after Create agent the real Settings → Agents, both lazily behind the app-shell providers they read. The buy-through test runs once per ending. Stubs re-export their real module. Requests to the hosted gateway that the test does not answer are refused, so nothing reaches a real backend.
- Docs: `docs/agent-guide/settings.md` (Macro computers walkthrough), `apps/web/AGENTS.md` (what the browser check covers).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/views/AgentsView.test.tsx`
- `apps/web/src/features/agents-view/views/NewChatPage.test.tsx`
- `apps/web/src/features/settings/Agents.test.tsx`
- `apps/web/src/features/settings/computers/browser-test/agent-settings.tsx`
- `apps/web/src/features/settings/computers/browser-test/buy-flow.browser.e2e.ts`
- `apps/web/src/features/settings/computers/browser-test/composer.tsx`
- `apps/web/src/features/settings/computers/browser-test/main.tsx`
- `apps/web/src/features/settings/computers/browser-test/providers.tsx`
- `apps/web/src/features/settings/computers/browser-test/stubs/access-requests.ts`
- `apps/web/src/features/settings/computers/browser-test/stubs/agents.ts`
- `apps/web/src/features/settings/computers/browser-test/stubs/booking-link-mention.ts`
- `apps/web/src/features/settings/computers/browser-test/stubs/bots.ts`
- `apps/web/src/features/settings/computers/browser-test/stubs/claude.ts`
- `apps/web/src/features/settings/computers/browser-test/stubs/fixture-state.ts`
- `apps/web/src/features/settings/computers/browser-test/stubs/harnesses.ts`
- `apps/web/src/features/settings/computers/browser-test/stubs/open-page.ts`
- `apps/web/src/features/settings/computers/browser-test/stubs/posthog.ts`
- `apps/web/src/features/settings/computers/browser-test/stubs/query-client.ts`
- `apps/web/src/features/settings/computers/browser-test/stubs/settings.ts`
- `apps/web/src/features/settings/computers/browser-test/stubs/split-layout.ts`

## Prior art

_not recorded_
