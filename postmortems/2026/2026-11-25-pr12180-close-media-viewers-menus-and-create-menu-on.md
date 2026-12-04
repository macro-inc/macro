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
source: backfilled
---

# fix(mobile): close media viewers, menus and create menu on navigation

[#12180](https://github.com/macro-inc/macro/pull/12180), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

An overlay could still stay open over the page a notification tap opened.
#11402 closed sheets on navigation, but only `MobileDrawer` and the shared `Dialog`
take part. Several overlays are built on Kobalte directly and are portaled to
the body. Their owner usually outlives the navigation: phones keep the pane
behind mounted for swipe-back, and app chrome never unmounts. So these stayed
over the new page, with their scroll lock and focus trap:

- the full-screen media viewers: attachments in channels, email, agent sessions
  and the composer (`MediaViewerDialog`), images and videos in Markdown, email
  images (`ImageGalleryPreview`) and AI chat images (`ImagePreview`)
- the create menu (`MobileCreateMenu`: Home/Calendar New, the vault, adding
  project tasks, the form builder)
- every shared `Dropdown` menu
- on tablets: the Launcher, and the Share dialogs (`ShareDialogFrame`, PR share)

Task: https://macro.com/app/task/01a20fd7-8cba-7420-bc24-9042d1842e9d

## Fix

These overlays use the same mechanism as #11402, `createCloseOnNavigation`.
On touch, the close request is the one an outside tap makes.

```
Kobalte Dialog root ──▶ <DialogClosesOnNavigation/> ──▶ createCloseOnNavigation
                           (reads the dialog's context: isOpen, close)
Dropdown root ─────────▶ holds open state ───────────▶ createCloseOnNavigation
```

`DialogClosesOnNavigation` reads the dialog's own context, so it works whether
the owner or Kobalte holds the open state. Desktop is unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/mobile/navigation-browser-test/sheets-close-on-navigation.browser.e2e.ts`
- `apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx`

## Prior art

_not recorded_
