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
source: backfilled
---

# fix: better url link handling

[#5049](https://github.com/macro-inc/macro/pull/5049), merged 2026-07-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

No more raw `window.open() `calls, now everything goes thru `openExternalUrl()`. App can now register external url interceptors.

Here we register two interceptors:
1. If this url happens to be a `mailto:` we open the Macro email composer.
2. If this url happens to be a `macro.com/app/*` link, and we are in the mobile app, we open inside the mobile app.

Additionally we fix the Tauri Deep Link plugin's handling during app cold starts.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/util/interceptMailtoLinks.test.ts`
- `apps/web/src/lib/core/util/macroAppUrl.test.ts`
- `apps/web/src/lib/core/util/url.test.ts`
- `apps/web/src/lib/tauri/macroLinkInterceptor.test.ts`
- `apps/web/tauri/navigation_plugin/src/tests.rs`

## Prior art

_not recorded_
