---
pr: 13271
title: "fix(teammate-sidebar): full-height panel on first paint, readable mail address"
date: 2026-12-03
area: "teammate-sidebar"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-creator/agent-creator-view.tsx"
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/channels-view/components/AgentDraftDetail.tsx"
  - "apps/web/src/features/channels-view/components/agent-draft-chat-host.tsx"
  - "apps/web/src/features/teammate-sidebar/AGENTS.md"
  - "apps/web/src/features/teammate-sidebar/browser-test/sidebar.browser.e2e.ts"
  - "apps/web/src/features/teammate-sidebar/browser-test/sidebar.tsx"
  - "apps/web/src/features/teammate-sidebar/views/panes/mail-pane.tsx"
  - "apps/web/src/features/teammate-sidebar/views/panes/pane-states.tsx"
  - "apps/web/src/features/teammate-sidebar/views/shared/teammate-sidebar-body.tsx"
  - "apps/web/src/features/teammate-sidebar/views/teammate-sidebar.tsx"
  - "apps/web/src/lib/i18n/locales/en/teammate-sidebar.ts"
severity: user-facing
source: enriched
---

# fix(teammate-sidebar): full-height panel on first paint, readable mail address

[#13271](https://github.com/macro-inc/macro/pull/13271), merged 2026-12-03.

## Symptom

The teammate sidebar could appear after the conversation, and its divider in a draft DM started below the header. The Mail pane also truncated its address.

## Root cause

The agent creator mounted the frame around the body only. Lazy imports delayed the outer sidebar, and Mail laid out the address within a truncated row.

## Fix

Agent creator hosts place `TeammateSidebarFrame` around header and body. The frame and panel load with the conversation while individual panes remain lazy. The Mail pane wraps the full address and uses a shorter empty state.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/teammate-sidebar/browser-test/sidebar.browser.e2e.ts` updates sidebar coverage.

## Prior art

None found.
