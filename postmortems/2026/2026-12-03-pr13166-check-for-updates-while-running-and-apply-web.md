---
pr: 13166
title: "fix(desktop): check for updates while running and apply web updates"
date: 2026-12-03
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/sidebar-next/app-update.ts"
  - "apps/web/src/features/calendar-view/views/composer/CalendarComposerHost.tsx"
  - "apps/web/src/features/calendar/primitives/create-event-composer-close-guard.test.ts"
  - "apps/web/src/features/calendar/primitives/create-event-composer-close-guard.ts"
  - "apps/web/src/features/dictation/primitives/create-recorded-dictation.ts"
  - "apps/web/src/features/dictation/primitives/create-voice-memo.ts"
  - "apps/web/src/features/passwords/primitives/vault.ts"
  - "apps/web/src/features/passwords/tests/import-dialog.test.tsx"
  - "apps/web/src/features/passwords/views/import-dialog.tsx"
  - "apps/web/src/features/saved-views/views/saved-view-leave-guard.tsx"
  - "apps/web/src/features/scheduling/views/booking-workspace-view.tsx"
  - "apps/web/src/lib/core/util/reloadForNewerBuild.test.ts"
  - "apps/web/src/lib/core/util/reloadForNewerBuild.ts"
  - "apps/web/src/lib/i18n/locales/da.ts"
  - "apps/web/src/lib/i18n/locales/de.ts"
  - "apps/web/src/lib/i18n/locales/en/nav.ts"
  - "apps/web/src/lib/i18n/locales/es.ts"
  - "apps/web/src/lib/i18n/locales/fi.ts"
  - "apps/web/src/lib/i18n/locales/fr.ts"
  - "apps/web/src/lib/i18n/locales/hi.ts"
  - "apps/web/src/lib/i18n/locales/id.ts"
  - "apps/web/src/lib/i18n/locales/it.ts"
  - "apps/web/src/lib/i18n/locales/ja.ts"
  - "apps/web/src/lib/i18n/locales/ko.ts"
  - "apps/web/src/lib/i18n/locales/nb.ts"
  - "apps/web/src/lib/i18n/locales/nl.ts"
  - "apps/web/src/lib/i18n/locales/pl.ts"
  - "apps/web/src/lib/i18n/locales/pt-PT.ts"
  - "apps/web/src/lib/i18n/locales/ru.ts"
  - "apps/web/src/lib/i18n/locales/sv.ts"
  - "apps/web/src/lib/i18n/locales/th.ts"
  - "apps/web/src/lib/i18n/locales/translated-from.json"
  - "apps/web/src/lib/i18n/locales/vi.ts"
  - "apps/web/src/lib/i18n/locales/zh-Hans.ts"
  - "apps/web/src/lib/i18n/locales/zh-Hant.ts"
  - "apps/web/src/lib/tauri/TauriProvider.tsx"
  - "apps/web/src/lib/tauri/bundle-auto-apply.test.ts"
  - "apps/web/src/lib/tauri/bundle-auto-apply.tsx"
  - "apps/web/src/lib/tauri/bundle-update-checks.test.ts"
  - "apps/web/src/lib/tauri/bundle-update-checks.ts"
  - "apps/web/src/lib/tauri/native-update-preparation.test.ts"
  - "apps/web/src/lib/tauri/native-update-preparation.ts"
  - "apps/web/src/lib/tauri/native-updates.test.ts"
  - "apps/web/src/lib/tauri/native-updates.ts"
  - "apps/web/src/observability/generated/native-update.ts"
  - "apps/web/src/observability/native-bundle-check.test.ts"
  - "apps/web/src/observability/native-bundle-check.ts"
  - "apps/web/src/observability/native-update.test.ts"
  - "apps/web/src/observability/native-update.ts"
  - "apps/web/tauri/src-tauri/Cargo.toml"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/src/desktop_update.rs"
  - "apps/web/tauri/src-tauri/src/desktop_update/desktop.rs"
  - "apps/web/tauri/src-tauri/src/desktop_update/desktop/test.rs"
  - "apps/web/tauri/src-tauri/src/desktop_update/report.rs"
  - "apps/web/tauri/src-tauri/src/desktop_update/report/test.rs"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(desktop): check for updates while running and apply web updates

[#13166](https://github.com/macro-inc/macro/pull/13166), merged 2026-12-03.

## Symptom

An open desktop app could miss a released web bundle until it restarted. Sleeping could also delay native update checks beyond their interval.

## Root cause

Desktop bundle checking ran only at startup and downloaded updates waited for a user action or other lifecycle transition. The native timer used monotonic time, which did not advance during sleep.

## Fix

Poll desktop bundles and check on focus or wake using wall-clock timing. Apply them when idle or backgrounded and guard reloads while work is unsaved or active. Make native checks account for wall-clock elapsed time.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/tauri/bundle-auto-apply.test.ts` and `bundle-update-checks.test.ts` cover idle application, holds, and polling. The desktop update test covers native timing.

## Prior art

None found.
