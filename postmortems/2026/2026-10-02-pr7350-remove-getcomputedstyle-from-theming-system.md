---
pr: 7350
title: "fix(ui): remove getComputedStyle from theming system"
date: 2026-10-02
area: "ui"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/GlobalHotkeys.tsx"
  - "apps/web/src/components/app/ReactiveFavicon.tsx"
  - "apps/web/src/components/ui/components/LogoProgress.tsx"
  - "apps/web/src/components/ui/components/Scroll.tsx"
  - "apps/web/src/components/ui/utils/monochromeIcons.ts"
  - "apps/web/src/features/block-agent/ui/PierreDiff.tsx"
  - "apps/web/src/features/block-pdf/component/placeables/Signature.tsx"
  - "apps/web/src/features/channel/Call/callkit-drawer-theme.ts"
  - "apps/web/src/features/channel/Call/use-callkit-theme-sync.ts"
  - "apps/web/src/features/channel/Participants/ParticipantsListItem.tsx"
  - "apps/web/src/features/email-message/rendering-adapter.ts"
  - "apps/web/src/features/email-message/theme.ts"
  - "apps/web/src/features/notifications/notification-platform.ts"
  - "apps/web/src/features/notifications/tests/notification-platform.test.ts"
  - "apps/web/src/features/settings/Appearance.tsx"
  - "apps/web/src/features/settings/Shortcuts.tsx"
  - "apps/web/src/features/setup/Module.tsx"
  - "apps/web/src/features/setup/SetupGraphic.tsx"
  - "apps/web/src/features/theme/components/ColorSwatch.tsx"
  - "apps/web/src/features/theme/signals/themeReactive.ts"
  - "apps/web/src/features/theme/signals/themeSignals.ts"
  - "apps/web/src/features/theme/types/themeTypes.ts"
  - "apps/web/src/features/theme/utils/__tests__/resolvedThemeColors.test.ts"
  - "apps/web/src/features/theme/utils/resolvedThemeColors.ts"
  - "apps/web/src/features/theme/utils/themeUtils.ts"
  - "apps/web/src/index.css"
  - "apps/web/src/lib/core/component/CustomScrollbar.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/HtmlRender.tsx"
  - "apps/web/src/lib/utils/favicon.ts"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: enriched
---

# fix(ui): remove getComputedStyle from theming system

[#7350](https://github.com/macro-inc/macro/pull/7350), merged 2026-10-02.

## Symptom

_not recorded_

## Root cause

Theme consumers relied on `getComputedStyle` to obtain resolved colors from the DOM.

## Fix

The theme system adds `resolvedThemeColors.ts` and routes affected consumers such as favicon, call UI, and email rendering through resolved theme values. `GlobalHotkeys.tsx` also schedules the end of theme previews.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/theme/utils/__tests__/resolvedThemeColors.test.ts` adds resolved color tests. The notification-platform tests update their theme input expectations.

## Prior art

None found.
