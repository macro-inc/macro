---
pr: 3526
title: "fix(ui): shove the mess under the bed"
date: 2026-05-26
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/invite-modal.tsx"
  - "js/app/packages/app/component/interactive-onboarding/MobileWebWelcome.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "js/app/packages/app/component/settings/Account.tsx"
  - "js/app/packages/app/component/settings/Agent.tsx"
  - "js/app/packages/app/component/settings/Team.tsx"
  - "js/app/packages/app/index.css"
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/channel/Input/ChannelInput.tsx"
  - "js/app/packages/channel/Participants/ParticipantsAddPanel.tsx"
  - "js/app/packages/core/component/AI/component/input/ChatInput.tsx"
  - "js/app/packages/theme/components/ThemeTools.tsx"
  - "js/app/packages/ui/components/ButtonGroup.tsx"
  - "js/app/packages/ui/components/Surface.tsx"
  - "js/app/packages/ui/index.ts"
severity: user-facing
source: enriched
---

# fix(ui): shove the mess under the bed

[#3526](https://github.com/macro-inc/macro/pull/3526), merged 2026-05-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Add `scrollbar-width: none` to the app stylesheet in `js/app/packages/app/index.css`. The rule hides the scrollbar for the styled element.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
