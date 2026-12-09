---
pr: 12180
title: "fix(mobile): close media viewers, menus and create menu on navigation"
date: 2026-11-25
area: "mobile"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/mobile/MobileCreateMenu.tsx"
  - "apps/web/src/components/app/mobile/close-on-navigation.ts"
  - "apps/web/src/components/app/mobile/navigation-browser-test/fixture.tsx"
  - "apps/web/src/components/app/mobile/navigation-browser-test/playwright.config.ts"
  - "apps/web/src/components/app/mobile/navigation-browser-test/sheets-close-on-navigation.browser.e2e.ts"
  - "apps/web/src/components/app/mobile/navigation-browser-test/warm-up.ts"
  - "apps/web/src/components/ui/components/Dropdown.tsx"
  - "apps/web/src/features/block-pr/hooks/usePrShare.tsx"
  - "apps/web/src/features/channel/Media/MediaViewerDialog.tsx"
  - "apps/web/src/features/command/Launcher.tsx"
  - "apps/web/src/lib/core/component/ImageGalleryPreview.tsx"
  - "apps/web/src/lib/core/component/ImagePreview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownImage.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownVideo.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareDialogFrame.tsx"
severity: user-facing
source: enriched
---

# fix(mobile): close media viewers, menus and create menu on navigation

[#12180](https://github.com/macro-inc/macro/pull/12180), merged 2026-11-25.

## Symptom

On touch, a media viewer or menu could stay open over the page opened by a notification tap.

## Root cause

Some portaled Kobalte overlays outlived navigation without using the shared dismissal hook.

## Fix

Add `DialogClosesOnNavigation` for direct dialog roots and wire touch `Dropdown` menus into the same close-on-navigation behavior. Use the helper in media and Create overlays.

## How it was found

_not recorded_

## Prevention

`mobile/navigation-browser-test/sheets-close-on-navigation.browser.e2e.ts` covers notification navigation with viewers and menus open.

## Prior art

- [#11402](https://github.com/macro-inc/macro/pull/11402): Added navigation dismissal to shared sheets and dialogs.
