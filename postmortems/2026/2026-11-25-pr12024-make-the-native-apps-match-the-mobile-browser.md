---
pr: 12024
title: "fix(mobile): make the native apps match the mobile browser"
date: 2026-11-25
area: "mobile"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/Layout.tsx"
  - "apps/web/src/components/app/mobile/MobileDockIsland.tsx"
  - "apps/web/src/components/app/mobile/MobilePageActionRow.test.tsx"
  - "apps/web/src/components/app/mobile/MobilePageCreateButton.test.tsx"
  - "apps/web/src/components/app/mobile/PullToRefresh.test.tsx"
  - "apps/web/src/components/app/mobile/SwipableRow.test.tsx"
  - "apps/web/src/components/app/mobile/glassPress.test.ts"
  - "apps/web/src/components/app/mobile/glassPress.ts"
  - "apps/web/src/components/app/mobile/rowPress.test.ts"
  - "apps/web/src/features/agents-view/components/ChatComposer.test.tsx"
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
  - "apps/web/src/features/agents-view/views/shared/conversation-context-menu/conversation-context-menu.test.tsx"
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/channel/Input/create-input-commands.ts"
  - "apps/web/src/features/channel/Input/tests/create-input-commands.test.ts"
  - "apps/web/src/features/command/mobile/MobileSearchInput.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.test.tsx"
  - "apps/web/src/features/email-thread/views/mobile-email-compose.test.tsx"
  - "apps/web/src/features/onboarding/components/onboarding.css"
  - "apps/web/src/index.css"
  - "apps/web/src/lib/core/component/AI/component/input/ChatInput.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ChatInput.tsx"
  - "apps/web/src/lib/core/directive/touchHandler.test.ts"
  - "apps/web/src/lib/core/mobile/haptics.test.ts"
  - "apps/web/src/routes/public-booking-shell.tsx"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/ui-conventions.md"
  - "docs/design/android-readiness-audit.md"
  - "docs/runbooks/android-release-tasks.md"
severity: user-facing
source: backfilled
---

# fix(mobile): make the native apps match the mobile browser

[#12024](https://github.com/macro-inc/macro/pull/12024), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

The iOS and Android apps imitated native controls: haptics on sends and button taps, an iOS-only press animation (scale plus a tap-centered spotlight), and a bevelled diagonal rim on touch glass. Together they felt like an imperfect copy of native UI. The apps should look and respond like the mobile web app, keeping haptics only to confirm gestures that have no cue under the finger.

## Fix

- Haptics stay only on gestures, unchanged from before: a medium impact when a long press fires (`touchHandler`, the mobile canvas), and a light one as a swipe row (`SwipableRow`) or pull to refresh crosses its threshold and backs off it, and as a dock reorder drag starts and moves a view (Customize dock).
- Remove the other haptics: channel, Agents and AI chat sends, and the native booking page's Back to Macro button. The Tauri haptics plugin stays registered, so this ships without a store release.
- Delete `glassPress.ts` and its iOS-only CSS (the `--glass-fill` background bridge and the press layers). Glass controls now get normal tap feedback on every platform.
- Touch `glass` and `island` draw a flat 1px hairline edge (`--color-edge-frame`) instead of the diagonal specular rim; the rim tokens are removed. Fills are unchanged: islands, pills and composers keep `bg-chrome` in both themes.
- Update the mobile rule, `apps/web/AGENTS.md`, the agent guide (navigation, channels, UI conventions) and the Android readiness docs.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_01QNf2TRTB4cgkJae1DzEuuq

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/mobile/MobilePageActionRow.test.tsx`
- `apps/web/src/components/app/mobile/MobilePageCreateButton.test.tsx`
- `apps/web/src/components/app/mobile/PullToRefresh.test.tsx`
- `apps/web/src/components/app/mobile/SwipableRow.test.tsx`
- `apps/web/src/components/app/mobile/glassPress.test.ts`
- `apps/web/src/components/app/mobile/rowPress.test.ts`
- `apps/web/src/features/agents-view/components/ChatComposer.test.tsx`
- `apps/web/src/features/agents-view/views/shared/conversation-context-menu/conversation-context-menu.test.tsx`
- `apps/web/src/features/channel/Input/tests/create-input-commands.test.ts`
- `apps/web/src/features/command/mobile/MobileSearchInput.test.tsx`
- `apps/web/src/features/command/mobile/MobileSearchResults.test.tsx`
- `apps/web/src/features/crm/views/crm-workspace.test.tsx`
- `apps/web/src/features/email-thread/views/mobile-email-compose.test.tsx`
- `apps/web/src/lib/core/component/AI/component/input/ChatInput.test.tsx`
- `apps/web/src/lib/core/directive/touchHandler.test.ts`
- `apps/web/src/lib/core/mobile/haptics.test.ts`

## Prior art

_not recorded_
