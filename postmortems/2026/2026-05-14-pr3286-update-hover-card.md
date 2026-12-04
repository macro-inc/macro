---
pr: 3286
title: "fix(ui): update hover card"
date: 2026-05-14
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/app/component/PropertyDisplayControl.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterProperty.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterPropertyPill.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterValueDateMulti.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterValueEntity.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterValueNumberMulti.tsx"
  - "js/app/packages/app/component/PropertyFilter/FilterValueSelectMulti.tsx"
  - "js/app/packages/app/component/interactive-onboarding/components/MockAppChrome.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/tasks/list-property-value.tsx"
  - "js/app/packages/app/component/settings/Account.tsx"
  - "js/app/packages/app/util/favicon.ts"
  - "js/app/packages/block-call/component/CallRecording/CallRecordingSectionShell.tsx"
  - "js/app/packages/block-call/component/CallRecording/CallRecordingTranscriptColumn.tsx"
  - "js/app/packages/block-call/component/CallTranscript.tsx"
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/email-date-selector.tsx"
  - "js/app/packages/channel/Call/CallControls/CallControlsPanelSmallRow.tsx"
  - "js/app/packages/channel/Call/CallOverlay.tsx"
  - "js/app/packages/channel/Call/InCallPanel/InCallPanelView.tsx"
  - "js/app/packages/channel/Message/ReactionChip.tsx"
  - "js/app/packages/core/component/LoadingSpinner.tsx"
  - "js/app/packages/core/component/Properties/component/propertyValue/CondensedPropertyValue.tsx"
  - "js/app/packages/core/component/ReferencesModal.tsx"
  - "js/app/packages/core/internal/ResizeDemo.tsx"
  - "js/app/packages/entity/src/components/Badges.tsx"
  - "js/app/packages/entity/src/composed/list-entity/call.tsx"
  - "js/app/packages/macro-icons/cover.svg"
  - "js/app/packages/macro-icons/macro-atom.svg"
  - "js/app/packages/macro-icons/macro-brain.svg"
  - "js/app/packages/macro-icons/macro-brand-loader copy.svg"
  - "js/app/packages/macro-icons/macro-brand-loader-alt.svg"
  - "js/app/packages/macro-icons/macro-camera.svg"
  - "js/app/packages/macro-icons/macro-canvas-1.svg"
  - "js/app/packages/macro-icons/macro-canvas-2.svg"
  - "js/app/packages/macro-icons/macro-chat-1.svg"
  - "js/app/packages/macro-icons/macro-chat-2.svg"
  - "js/app/packages/macro-icons/macro-clipboard.svg"
  - "js/app/packages/macro-icons/macro-cmd.svg"
  - "js/app/packages/macro-icons/macro-code.svg"
  - "js/app/packages/macro-icons/macro-copy.svg"
  - "js/app/packages/macro-icons/macro-create-b.svg"
  - "js/app/packages/macro-icons/macro-create.svg"
  - "js/app/packages/macro-icons/macro-dice.svg"
  - "js/app/packages/macro-icons/macro-document.svg"
  - "js/app/packages/macro-icons/macro-download.svg"
  - "js/app/packages/macro-icons/macro-email.svg"
  - "js/app/packages/macro-icons/macro-figma.svg"
  - "js/app/packages/macro-icons/macro-file-plus.svg"
  - "js/app/packages/macro-icons/macro-folder.svg"
  - "js/app/packages/macro-icons/macro-globe.svg"
  - "js/app/packages/macro-icons/macro-group-bracket-left.svg"
  - "js/app/packages/macro-icons/macro-group-bracket-right.svg"
  - "js/app/packages/macro-icons/macro-group.svg"
  - "js/app/packages/macro-icons/macro-image.svg"
  - "js/app/packages/macro-icons/macro-import.svg"
  - "js/app/packages/macro-icons/macro-logo-badge.svg"
  - "js/app/packages/macro-icons/macro-logo.svg"
  - "js/app/packages/macro-icons/macro-macro.svg"
  - "js/app/packages/macro-icons/macro-person-2.svg"
  - "js/app/packages/macro-icons/macro-person.svg"
  - "js/app/packages/macro-icons/macro-plus-square.svg"
  - "js/app/packages/macro-icons/macro-rss.svg"
  - "js/app/packages/macro-icons/macro-save.svg"
  - "js/app/packages/macro-icons/macro-sidebar.svg"
  - "js/app/packages/macro-icons/macro-split-horizontal.svg"
  - "js/app/packages/macro-icons/macro-split-vertical.svg"
  - "js/app/packages/macro-icons/macro-star.svg"
  - "js/app/packages/macro-icons/macro-subscription.svg"
  - "js/app/packages/macro-icons/macro-trash.svg"
  - "js/app/packages/macro-icons/macro-unknown.svg"
  - "js/app/packages/macro-icons/macro-upload.svg"
  - "js/app/packages/macro-icons/macro-x.svg"
  - "js/app/packages/macro-icons/macro.svg"
  - "js/app/packages/macro-icons/new-split.svg"
  - "js/app/packages/macro-icons/pixel/add.svg"
  - "js/app/packages/macro-icons/pixel/ai-alt.svg"
  - "js/app/packages/macro-icons/pixel/ai.svg"
  - "js/app/packages/macro-icons/pixel/arrow-down-left.svg"
  - "js/app/packages/macro-icons/pixel/arrow-down-right.svg"
  - "js/app/packages/macro-icons/pixel/arrow-down.svg"
  - "js/app/packages/macro-icons/pixel/arrow-forward.svg"
  - "js/app/packages/macro-icons/pixel/arrow-left.svg"
  - "js/app/packages/macro-icons/pixel/arrow-reply-all.svg"
  - "js/app/packages/macro-icons/pixel/arrow-reply.svg"
  - "js/app/packages/macro-icons/pixel/arrow-right.svg"
  - "js/app/packages/macro-icons/pixel/arrow-up-left.svg"
  - "js/app/packages/macro-icons/pixel/arrow-up-right.svg"
  - "js/app/packages/macro-icons/pixel/arrow-up.svg"
  - "js/app/packages/macro-icons/pixel/broadcast.svg"
  - "js/app/packages/macro-icons/pixel/building.svg"
  - "js/app/packages/macro-icons/pixel/canvas.svg"
  - "js/app/packages/macro-icons/pixel/caret-down.svg"
  - "js/app/packages/macro-icons/pixel/caret-left.svg"
  - "js/app/packages/macro-icons/pixel/caret-right.svg"
  - "js/app/packages/macro-icons/pixel/caret-up.svg"
  - "js/app/packages/macro-icons/pixel/channel.svg"
  - "js/app/packages/macro-icons/pixel/chat.svg"
  - "js/app/packages/macro-icons/pixel/clipboard.svg"
  - "js/app/packages/macro-icons/pixel/code.svg"
paths_total: 150
severity: user-facing
source: enriched
---

# fix(ui): update hover card

[#3286](https://github.com/macro-inc/macro/pull/3286), merged 2026-05-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`MockAppChrome.tsx` and `list-property-value.tsx` remove nested hover-card wrappers around buttons. Property filter components also switch several icons to the shared icon imports.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3205](https://github.com/macro-inc/macro/pull/3205): Earlier hover-card cleanup.
