---
pr: 74
title: "fix: document mention split activation switching focus"
date: 2025-11-12
area: "repo"
crates: []
paths:
  - "js/app/biome.jsonc"
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/app/component/UnifiedListView.tsx"
  - "js/app/packages/app/component/dock/CreateMenu.tsx"
  - "js/app/packages/app/component/dock/Dock.tsx"
  - "js/app/packages/app/component/rightbar/Rightbar.tsx"
  - "js/app/packages/app/signal/emailAuth.ts"
  - "js/app/packages/block-channel/component/UserIconWithContact.tsx"
  - "js/app/packages/block-email/component/Block.tsx"
  - "js/app/packages/block-md/component/MarkdownEditor.tsx"
  - "js/app/packages/block-theme/components/ThemeEditorAdvanced.tsx"
  - "js/app/packages/block-theme/components/ThemeEditorBasic.tsx"
  - "js/app/packages/block-theme/components/ThemeList.tsx"
  - "js/app/packages/block-theme/components/ThemeTools.tsx"
  - "js/app/packages/block-theme/constants.ts"
  - "js/app/packages/block-theme/signals/themeReactive.ts"
  - "js/app/packages/block-theme/signals/themeSignals.ts"
  - "js/app/packages/block-theme/utils/themeMigrations.ts"
  - "js/app/packages/block-theme/utils/themeUtils.ts"
  - "js/app/packages/core/component/AI/component/input/useChatInput.tsx"
  - "js/app/packages/core/component/AI/component/input/useChatMarkdownArea.tsx"
  - "js/app/packages/core/component/ItemPreview.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/BlockLink.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/ContactMention.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "js/app/packages/core/component/Notifications.tsx"
  - "js/app/packages/core/component/References.tsx"
  - "js/app/packages/core/hotkey/hotkeys.ts"
  - "js/app/packages/core/mobile/isTouchDevice.ts"
  - "js/app/packages/core/tests/date.test.ts"
  - "js/app/packages/core/util/createControlledOpenSignal.ts"
  - "js/app/packages/core/util/useSplitNavigationHandler.ts"
  - "js/app/packages/macro-entity/src/components/Entity.tsx"
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
severity: user-facing
source: backfilled
---

# fix: document mention split activation switching focus

[#74](https://github.com/macro-inc/macro/pull/74), merged 2025-11-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

if we have splits A | B and B is in focus, I don't want clicking a reference to B in split A to cause the focus to to shift. I added this mouse down handler in soup but there are other mention nodes in the app that should replicate this behavior. however this is kind of brittle and doesn't really repro well on other nodes. this is a quick fix but Im happy to think of a better solution here.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/core/tests/date.test.ts`

## Prior art

_not recorded_
