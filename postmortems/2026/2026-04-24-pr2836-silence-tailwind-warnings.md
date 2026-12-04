---
pr: 2836
title: "fix(ui): silence tailwind warnings"
date: 2026-04-24
area: "ui"
crates: []
paths:
  - "js/.zed/settings.json"
  - "js/app/biome.jsonc"
  - "js/app/packages/app/component/GlobalHotkeys.tsx"
  - "js/app/packages/app/component/ReactiveFavicon.tsx"
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/app/component/auth/store.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-mobile-create-button.tsx"
  - "js/app/packages/app/component/settings/Appearance.tsx"
  - "js/app/packages/app/index.css"
  - "js/app/packages/block-email/component/EmailMessageBody.tsx"
  - "js/app/packages/block-pdf/component/placeables/Signature.tsx"
  - "js/app/packages/core/component/BozzyBracket.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/ThemeMention.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/text-paste/textPastePlugin.ts"
  - "js/app/packages/core/email/tests/email-rendering.pw.ts"
  - "js/app/packages/notifications/notification-platform.ts"
  - "js/app/packages/theme/components/ColorSwatch.tsx"
  - "js/app/packages/theme/components/ThemeEditorAdvanced.tsx"
  - "js/app/packages/theme/components/ThemeEditorBasic.tsx"
  - "js/app/packages/theme/components/ThemeList.tsx"
  - "js/app/packages/theme/components/ThemeTools.tsx"
  - "js/app/packages/theme/constants.ts"
  - "js/app/packages/theme/signals/themeReactive.ts"
  - "js/app/packages/theme/signals/themeSignals.ts"
  - "js/app/packages/theme/types/themeTypes.ts"
  - "js/app/packages/theme/utils/__tests__/themeValidation.test.ts"
  - "js/app/packages/theme/utils/colorUtil.ts"
  - "js/app/packages/theme/utils/themeMigrations.ts"
  - "js/app/packages/theme/utils/themeUtils.ts"
  - "js/app/packages/theme/utils/themeValidation.ts"
  - "js/app/tsconfig.json"
  - "js/app/vitest.config.ts"
severity: user-facing
source: enriched
---

# fix(ui): silence tailwind warnings

[#2836](https://github.com/macro-inc/macro/pull/2836), merged 2026-04-24.

## Symptom

The editor reported CSS warnings in Tailwind stylesheets.

## Root cause

The CSS language-server configuration did not exclude the standard CSS checker for those styles.

## Fix

Enable the Tailwind CSS language server and disable the standard VS Code CSS server for CSS in `js/.zed/settings.json`. The patch also relocates the theme package and updates consumers and the Biome path.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
