---
pr: 8220
title: "fix(web): support the Safari 16.4 webview floor and guard compatibility"
date: 2026-11-01
area: "web"
crates:
  - "collaboration"
  - "web"
paths:
  - ".github/workflows/web-app-check-main.yml"
  - "apps/web/AGENTS.md"
  - "apps/web/package.json"
  - "apps/web/src/features/email-compose/primitives/draft-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-persistence.ts"
  - "apps/web/src/features/meetings/browser/meeting-media.test.ts"
  - "apps/web/src/features/meetings/browser/meeting-media.ts"
  - "apps/web/src/features/meetings/primitives/meeting-media.test.ts"
  - "apps/web/src/features/meetings/primitives/meeting-media.ts"
  - "apps/web/src/features/notifications/components/BrowserNotificationModal.tsx"
  - "apps/web/src/features/notifications/components/PlatformNotificationProvider.tsx"
  - "apps/web/src/features/notifications/notifications-blocked-message.ts"
  - "apps/web/src/features/notifications/tests/browser-notification.test.ts"
  - "apps/web/src/features/settings/Notifications.tsx"
  - "apps/web/src/features/slack-import/queries/import-source.test.ts"
  - "apps/web/src/features/slack-import/queries/import-source.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/popup/popupPlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils.ts"
  - "apps/web/src/lib/core/util/abort-signal.test.ts"
  - "apps/web/src/lib/core/util/abort-signal.ts"
  - "apps/web/src/lib/filesystem/open.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.ts"
  - "apps/web/src/lib/queries/email/server-sends.test.ts"
  - "apps/web/src/lib/queries/email/server-sends.ts"
  - "apps/web/src/lib/queries/soup/request-timeout.test.ts"
  - "apps/web/src/lib/queries/soup/request-timeout.ts"
  - "apps/web/src/lib/split-router/router/runner.ts"
  - "apps/web/src/lib/split-router/tests/router.test.ts"
  - "apps/web/src/lib/tauri/notification.test.ts"
  - "apps/web/src/lib/tauri/notification.ts"
  - "apps/web/vite.base.ts"
  - "docs/development/style-guide.md"
  - "packages/collaboration/src/sync-service/source.test.ts"
  - "packages/collaboration/src/sync-service/source.ts"
  - "tooling/just/check.just"
  - "tooling/platform-compat/AGENTS.md"
  - "tooling/platform-compat/CLAUDE.md"
  - "tooling/platform-compat/bun.lock"
  - "tooling/platform-compat/eslint.config.ts"
  - "tooling/platform-compat/package.json"
  - "tooling/platform-compat/src/browser-floor-rule.ts"
  - "tooling/platform-compat/src/browser-floor.ts"
  - "tooling/platform-compat/src/check-native-permissions.ts"
  - "tooling/platform-compat/src/compat-data.ts"
  - "tooling/platform-compat/src/lint-web.ts"
  - "tooling/platform-compat/src/native-permissions.ts"
  - "tooling/platform-compat/src/web-sources.ts"
  - "tooling/platform-compat/test/browser-floor-rule.test.ts"
  - "tooling/platform-compat/test/native-permissions.test.ts"
  - "tooling/platform-compat/tsconfig.json"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/web_app_check_main.rs"
severity: user-facing
source: backfilled
---

# fix(web): support the Safari 16.4 webview floor and guard compatibility

[#8220](https://github.com/macro-inc/macro/pull/8220), merged 2026-11-01.

## Symptom

_not recorded_

## Root cause

The web build targeted `esnext`, but the app also runs in Safari and in the iOS
app's WKWebView, which follows the device's iOS version. Code assumed APIs that
only Safari 17.4 has:

- `AbortSignal.any` (Safari 17.4) builds the signal for every Soup list request
  and for the server send-status reader. Below 17.4 it throws before the
  request is sent: mail and Home show "couldn't be loaded" and send status never
  refreshes. Reproduced with the production bundle in WebKit 16.4: the inbox
  list and `PendingEmailSends` requests are never sent on `main`, and are sent
  and rendered on this branch.
- `Promise.withResolvers` (Safari 17.4) is used by the split router, the
  collaboration sync source and email draft removal. Today zone.js, loaded by
  the observability package, replaces the window's `Promise` with one that has
  `withResolvers`, which hides the problem; the code should not depend on that.
- A webview without camera and microphone permission has no
  `navigator.mediaDevices`; call setup then said "Microphone is unavailable.
  Check the device" instead of naming the cause.
- The markdown caret code called `getRangeAt(0)` when the DOM selection had no
  range (iOS clears it when focus leaves the editor), which throws
  `IndexSizeError`.
- `new Notification()` throws "Illegal constructor" on Chrome for Android.
- The macOS notification permission request can fail with `UNErrorDomain 1`
  ("Notifications are not allowed"), which left the user with no guidance.

## Fix

`apps/web/package.json` `browserslist` is the single list of supported
browsers. Vite builds to it, and a lint checks source against it:

```
browserslist (safari/ios 16.4, chrome 111, firefox 128)
   ├─ vite.base.ts  → esbuild build.target
   └─ tooling/platform-compat
        ├─ ESLint rule platform-compat/browser-floor  (MDN browser-compat-data)
        └─ native permission check (Info.plist usage strings + macOS entitlements)
              ↑ run by `just check` and the Web App Check CI job
```

The floor is Safari/iOS 16.4: startup chunks contain regex lookbehind literals
(`@pierre/diffs`, the KaTeX transformer), which older WebKit cannot parse, so
the app cannot start below it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/draft-persistence.test.ts`
- `apps/web/src/features/meetings/browser/meeting-media.test.ts`
- `apps/web/src/features/meetings/primitives/meeting-media.test.ts`
- `apps/web/src/features/notifications/tests/browser-notification.test.ts`
- `apps/web/src/features/slack-import/queries/import-source.test.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/utils.test.ts`
- `apps/web/src/lib/core/util/abort-signal.test.ts`
- `apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts`
- `apps/web/src/lib/queries/email/server-sends.test.ts`
- `apps/web/src/lib/queries/soup/request-timeout.test.ts`
- `apps/web/src/lib/split-router/tests/router.test.ts`
- `apps/web/src/lib/tauri/notification.test.ts`
- `packages/collaboration/src/sync-service/source.test.ts`
- `tooling/platform-compat/test/browser-floor-rule.test.ts`
- `tooling/platform-compat/test/native-permissions.test.ts`

## Prior art

_not recorded_
