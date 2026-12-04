---
pr: 5049
title: "fix: better url link handling"
date: 2026-07-21
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/Layout.tsx"
  - "apps/web/src/components/app/mailto-interceptor.ts"
  - "apps/web/src/components/app/mailtoComposerHandler.ts"
  - "apps/web/src/features/block-email/component/EmailMessageBody.tsx"
  - "apps/web/src/features/block-email/component/compose/SignaturePreview.tsx"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/property/editors/inline/InlineLinkEditor.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/LinkWithPreview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/HtmlRender.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/FloatingLinkMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/links/linksPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/text-paste/textPastePlugin.ts"
  - "apps/web/src/lib/core/component/Link.tsx"
  - "apps/web/src/lib/core/util/interceptMailtoLinks.test.ts"
  - "apps/web/src/lib/core/util/interceptMailtoLinks.ts"
  - "apps/web/src/lib/core/util/macroAppUrl.test.ts"
  - "apps/web/src/lib/core/util/macroAppUrl.ts"
  - "apps/web/src/lib/core/util/url.test.ts"
  - "apps/web/src/lib/core/util/url.ts"
  - "apps/web/src/lib/tauri/macroLinkInterceptor.test.ts"
  - "apps/web/src/lib/tauri/macroLinkInterceptor.ts"
  - "apps/web/src/lib/tauri/navigation.ts"
  - "apps/web/tauri/navigation_plugin/src/lib.rs"
  - "apps/web/tauri/navigation_plugin/src/scheme.rs"
  - "apps/web/tauri/navigation_plugin/src/tests.rs"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tauri/src-tauri/src/share_target.rs"
  - "apps/web/tauri/src-tauri/src/share_target/ios.rs"
  - "apps/web/vitest.config.ts"
severity: user-facing
source: enriched
---

# fix: better url link handling

[#5049](https://github.com/macro-inc/macro/pull/5049), merged 2026-07-21.

## Symptom

_not recorded_

## Root cause

Link-opening paths used direct window opens and a separate mail-link interceptor, without a shared interception path.

## Fix

Callers route through `openExternalUrl`. Registered handlers open mail links in the composer and app links within the mobile app. The Tauri deep-link startup path also handles cold starts.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
