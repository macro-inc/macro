---
pr: 318
title: "fix(agent-creator): add visible dismiss controls and clean route exit"
date: 2026-12-08
area: "agent-creator"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/view-restoration.ts"
  - "apps/web/src/features/agent-creator/AGENTS.md"
  - "apps/web/src/features/agent-creator/agent-creator-view.tsx"
  - "apps/web/src/features/agent-creator/components/creator-footer.tsx"
  - "apps/web/src/features/agent-creator/core/add-state.ts"
  - "apps/web/src/features/agent-creator/leave-agent-creator.test.ts"
  - "apps/web/src/features/agent-creator/leave-agent-creator.ts"
  - "apps/web/src/features/agent-creator/views/agent-creator-conversation.test.tsx"
  - "apps/web/src/features/agent-creator/views/agent-creator-conversation.tsx"
  - "apps/web/src/features/agent-creator/views/shared/creator-form.tsx"
  - "apps/web/src/features/agent-creator/views/shared/creator-message.tsx"
  - "apps/web/src/features/agent-creator/views/shared/dismiss-guards.ts"
  - "apps/web/src/features/agents-view/route-views.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/agents-view/views/agents-sidebar/teammate-agents-section.tsx"
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/teammate-sidebar/views/teammate-sidebar-panel.tsx"
  - "apps/web/src/lib/i18n/locales/en/agent-creator.ts"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/settings.md"
  - "postmortems/2026/2026-12-08-pr14926-add-visible-dismiss-controls-and-clean-route-exit.md"
severity: user-facing
source: written
---

# fix(agent-creator): add visible dismiss controls and clean route exit

[#318](https://github.com/macro-inc/macro-internal/pull/318).

## Symptom

Clicking Invite agent opened the agent teammate creator with no visible Close (`X`) or Cancel button, no Escape or backdrop dismissal, and returning to Agents after leaving reopened a fresh creator so users felt stuck inside the flow.

## Root cause

`AgentCreatorConversation`, `CreatorFooter`, and `AgentCreatorView` fallback states rendered no dismiss control and registered no Escape or backdrop handler; the only dismiss button was a hover-only `X` on `AgentDraftRow` in `TeammateAgentsSection`, which called `dismissAgentDraft` without leaving the `/app/agents/dm/agent-draft-<id>` route. At the same time, `AgentsRouteView` passed the ephemeral `agent-draft-` URL into `useViewRestoration()`, so navigating away or clicking Agents in the app sidebar (`resume: true`) restored the dead draft URL and triggered `AgentsRouteView` to open a new draft in its place.

## Fix

Added an always-visible accessible `X` button in the creator card header and in `AgentCreatorView` fallback states, a `Cancel` button on Step 1, Escape key dismissal (scoped to active splits with no top-layer overlay), and outside-backdrop click dismissal (blocked only while an Add request is in flight). Routed dismissal through `leaveAgentCreator` across Agents, standalone channel splits, and Chat, kept the active sidebar draft row's `X` visible and wired it to leave the draft route, and filtered `agent-draft-` routes out of Agents view restoration via `shouldCaptureAgentsRoute`.

## How it was found

User report and code inspection across `agent-creator`, `agents-view`, `NewChannelBlockAdapter`, and `view-restoration`.

## Prevention

Added `leave-agent-creator.test.ts` (route exit across all hosts, view-restoration exclusion, and in-flight add guard) and unmocked interactive tests in `agent-creator-conversation.test.tsx` (Close, Cancel, Escape, overlay guard, backdrop click vs drag-out, in-flight add recovery, and clean reopen/reset).

## Prior art

- [#13366](https://github.com/macro-inc/macro/pull/13366) `postmortems/2026/2026-12-03-pr13366-an-agent-being-invited-lasts-only-while-its.md`: made agent drafts tab-memory only and added the hover-only sidebar row X without leaving the draft route.
- [#14209](https://github.com/macro-inc/macro/pull/14209) `postmortems/2026/2026-12-06-pr14209-open-a-fresh-agent-creator-for-a-draft-url-the-tab-doesn-t-know.md`: replaced unknown draft URLs in `AgentsRouteView` with a fresh draft, which amplified stale draft URLs retained by view restoration.
- [#14021](https://github.com/macro-inc/macro/pull/14021) `postmortems/2026/2026-12-04-pr14021-leave-an-agents-page-with-nothing-behind-it.md`: introduced `leaveAgentsPage` so leaving a single-entry Agents page replaces with a fresh `agentPageRequest` instead of trapping Back.
