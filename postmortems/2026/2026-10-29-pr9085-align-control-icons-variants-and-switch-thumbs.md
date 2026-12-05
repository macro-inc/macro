---
pr: 9085
title: "fix(ui): align control icons, variants, and switch thumbs"
date: 2026-10-29
area: "ui"
crates:
  - "web"
paths:
  - ".agents/rules/web/design-system.md"
  - ".agents/rules/web/ui-primitives.md"
  - "apps/web/src/components/app/tab-layout/DesktopTabStrip.tsx"
  - "apps/web/src/components/date-time-range/date-time-range-fields.tsx"
  - "apps/web/src/components/date-time-range/time-range-editor.tsx"
  - "apps/web/src/components/ui/components/CopyButton.docs.tsx"
  - "apps/web/src/components/ui/components/HoldButton.docs.tsx"
  - "apps/web/src/components/ui/components/InputGroup.docs.tsx"
  - "apps/web/src/components/ui/components/InputGroup.tsx"
  - "apps/web/src/components/ui/components/Tabs.docs.tsx"
  - "apps/web/src/components/ui/components/Tabs.tsx"
  - "apps/web/src/components/ui/components/ToggleSwitch.docs.tsx"
  - "apps/web/src/components/ui/components/ToggleSwitch.tsx"
  - "apps/web/src/components/ui/components/Toolbar.docs.tsx"
  - "apps/web/src/features/block-ai/components/properties-panel.tsx"
  - "apps/web/src/features/block-ai/components/tool-bar.tsx"
  - "apps/web/src/features/block-canvas/components/arrange-controls.tsx"
  - "apps/web/src/features/block-canvas/views/canvas-toolbars.tsx"
  - "apps/web/src/features/block-database/component/WebhooksDialog.tsx"
  - "apps/web/src/features/block-md/component/FindAndReplace.tsx"
  - "apps/web/src/features/block-md/component/FormatTools.tsx"
  - "apps/web/src/features/block-md/component/MarkdownPopup.tsx"
  - "apps/web/src/features/block-spreadsheet/SpreadsheetDemo.tsx"
  - "apps/web/src/features/block-write/components/DocxFindBar.tsx"
  - "apps/web/src/features/block-write/components/DocxToolbar.tsx"
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/channel/Input/ComposerAddMenu.tsx"
  - "apps/web/src/features/channel/Input/FormatButtons.tsx"
  - "apps/web/src/features/channel/Message/ReactionChip.tsx"
  - "apps/web/src/features/crm/activity-tasks-adapter.tsx"
  - "apps/web/src/features/email-view/components/EmailDetailView.tsx"
  - "apps/web/src/features/external-view/route-views.tsx"
  - "apps/web/src/features/local-runtime/views/local-runtime-setup-dialog.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
  - "apps/web/src/features/routines/routine-template.tsx"
  - "apps/web/src/features/routines/views/routine-detail.tsx"
  - "apps/web/src/features/routines/views/routine-template-view.tsx"
  - "apps/web/src/features/routines/views/share-template-dialog.tsx"
  - "apps/web/src/features/whatsapp-linked/components/chat-list.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/accessory/CodeBoxAccessory.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/FloatingFormatMenu.tsx"
  - "apps/web/src/lib/core/component/Lightbox/Lightbox.tsx"
severity: user-facing
source: enriched
---

# fix(ui): align control icons, variants, and switch thumbs

[#9085](https://github.com/macro-inc/macro/pull/9085), merged 2026-10-29.

## Symptom

Compact controls could show oversized icons, navigation and retry actions could look primary, and checked switch thumbs changed with the theme.

## Root cause

The shared button migration left some glyphs without dimensions and some quiet actions without a variant. Switch thumb styling inherited theme-dependent checked colors.

## Fix

The affected controls explicitly size their glyphs and use ghost styling for quiet actions. Shared switch styling keeps the thumb white and changes the track when checked.

## How it was found

_not recorded_

## Prevention

`.agents/rules/web/design-system.md` and `ui-primitives.md` record the button variant and switch color rules.

## Prior art

None found.
