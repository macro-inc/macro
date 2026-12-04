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
source: enriched
---

# fix(web): support the Safari 16.4 webview floor and guard compatibility

[#8220](https://github.com/macro-inc/macro/pull/8220), merged 2026-11-01.

## Symptom

On WebKit 16.4, inbox and Home requests could fail before being sent and pending email send status did not refresh. Other paths could fail on unavailable media, selection, or notification APIs.

## Root cause

The web build targeted `esnext` and runtime code directly used APIs above the supported browser floor, including `AbortSignal.any` and `Promise.withResolvers`.

## Fix

Use compatible signal and deferred promise helpers and guard unavailable browser and native APIs. Derive the Vite build target from the supported browser list and add the platform compatibility tooling.

## How it was found

The PR body records a production-bundle reproduction in WebKit 16.4.

## Prevention

`tooling/platform-compat` adds checks for the browser API floor and native permissions, invoked from the web app check workflow.

## Prior art

None found.
