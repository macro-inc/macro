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
source: backfilled
---

# fix(ui): align control icons, variants, and switch thumbs

[#9085](https://github.com/macro-inc/macro/pull/9085), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Some action icons lacked explicit dimensions after the shared Button migration, allowing oversized glyphs in compact controls. A few navigation and retry actions also inherited primary emphasis, and checked switch thumbs changed color with the theme.

## Fix

- Give action and toolbar glyphs explicit sizes across composers, editors, viewers, and shared control examples without changing button hit targets or handlers.
- Keep email Back, routine template navigation, and inline pagination retry actions visually quiet with explicit ghost variants.
- Keep switch thumbs white in both checked and unchecked states while preserving track styling and motion.
- Replace document-toolbar descendant SVG sizing with dimensions on each glyph.
- Preserve square icon-only tabs when narrow channel headers collapse, without relying on percentage-height tooltip wrappers.
- Clarify shared control guidance for action variants and icon sizing.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
