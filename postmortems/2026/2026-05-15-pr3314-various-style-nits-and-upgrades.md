---
pr: 3314
title: "fix(style): various style nits and upgrades"
date: 2026-05-15
area: "style"
crates: []
paths:
  - "js/app/packages/app/component/EntitySelectionToolbarModal.tsx"
  - "js/app/packages/app/component/command/CommandMenu.tsx"
  - "js/app/packages/app/component/property-edit-modal/PropertyEditorModal.tsx"
  - "js/app/packages/app/component/side-panel/SidePanel.tsx"
  - "js/app/packages/app/index.css"
  - "js/app/packages/block-md/component/sidepanel/MarkdownSidePanelSections.tsx"
  - "js/app/packages/core/component/ForwardToChannel.tsx"
  - "js/app/packages/core/component/RecipientSelector.tsx"
  - "js/app/packages/core/component/TopBar/ShareButton.tsx"
severity: user-facing
source: enriched
---

# fix(style): various style nits and upgrades

[#3314](https://github.com/macro-inc/macro/pull/3314), merged 2026-05-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Wrap the entity selection toolbar in a `Layer` and restyle its container in `js/app/packages/app/component/EntitySelectionToolbarModal.tsx`. Use the shared `Button` in its action controls.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
