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
source: backfilled
---

# fix(desktop): check for updates while running and apply web updates

[#13166](https://github.com/macro-inc/macro/pull/13166), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

The desktop app only learned about a new version after it was quit and reopened, and then the person still had to click **Update** in the rail.

- Web (OTA) bundles were checked once, when the app started. The foreground re-check exists only on mobile, so an open desktop app never heard of a production deploy. A downloaded bundle then waited for the **Update** click, for the window to be hidden, or for the next launch.
- Native app updates were checked every six hours on a monotonic timer, which stops while the computer sleeps. A laptop that sleeps overnight could go much longer than six hours without a check, and nothing checked when the person came back.

A production desktop app polls the production auth service, which offers only the production web deploy (`macro.com/app/bundle-manifest.json`). Field data confirms released desktop builds only ever load production bundles.

## Fix

```
web bundle (desktop, from the page)

  every 30 min ─┐
  focus / wake ─┼─(≥10 min since last check)─► check_for_update
                │
  status Completed ─► apply when:
     (window hidden or unfocused, or 60 s without input)
     AND no reload hold AND no text being typed AND not preparing Restart
     ─► save editors + flush query persistence (≤15 s)
     ─► perform_update ─► reload ─► "Page reloaded to start latest version of Macro."

native app (Rust)

  check ─► wait until wall clock ≥ due (read every 60 s, so sleep counts)
       ◄─ or a request: window focus ≥6 h after the last check, bundle_required
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/primitives/create-event-composer-close-guard.test.ts`
- `apps/web/src/features/passwords/tests/import-dialog.test.tsx`
- `apps/web/src/lib/core/util/reloadForNewerBuild.test.ts`
- `apps/web/src/lib/tauri/bundle-auto-apply.test.ts`
- `apps/web/src/lib/tauri/bundle-update-checks.test.ts`
- `apps/web/src/lib/tauri/native-update-preparation.test.ts`
- `apps/web/src/lib/tauri/native-updates.test.ts`
- `apps/web/src/observability/native-bundle-check.test.ts`
- `apps/web/src/observability/native-update.test.ts`

## Prior art

_not recorded_
