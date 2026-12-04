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
source: enriched
---

# fix(mobile): make the native apps match the mobile browser

[#12024](https://github.com/macro-inc/macro/pull/12024), merged 2026-11-25.

## Symptom

Native touch controls used different press effects and styling from the mobile web app.

## Root cause

The native app installed an iOS glass press animation and applied tap haptics to sends and selected controls. Touch surfaces also drew a beveled rim.

## Fix

Remove `glassPress.ts` and its styles and replace the touch rim with a flat hairline. Keep haptic feedback for gesture thresholds and remove it from sends and the booking page action.

## How it was found

_not recorded_

## Prevention

Update native gesture feedback coverage in `lib/core/mobile/haptics.test.ts`.

## Prior art

None found.
