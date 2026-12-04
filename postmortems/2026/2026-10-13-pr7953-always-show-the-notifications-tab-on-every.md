---
pr: 7953
title: "fix(settings): always show the Notifications tab on every platform"
date: 2026-10-13
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/Account.tsx"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "apps/web/src/lib/core/constant/settingsTabsAvailability.test.ts"
  - "apps/web/src/lib/core/constant/settingsTabsConfig.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(settings): always show the Notifications tab on every platform

[#7953](https://github.com/macro-inc/macro/pull/7953), merged 2026-10-13.

## Symptom

In the desktop app, Settings had no **Notifications** entry; the notification switch showed up inside **Account** instead. On the web app the dedicated Notifications page was present. The settings layout should be identical across desktop and web.

Reported in #bug-reports by Peter Chinman; fix requested by Eric Hayes.

## Root cause

The Notifications tab was gated on the remote PostHog flag `enable-notification-settings`, and `Account` rendered the legacy notification toggle whenever that flag resolved off. Remote flag evaluation can differ per client, so the nav layout depended on which answer each client got.

## Fix

- Graduate the flag: `Notifications` is a standing Personal tab in `useSettingsTabAvailable` on every platform; the `enableNotificationSettings` definition is removed.
- `Account` no longer renders the flag-off `NotificationToggle` row (the Notifications page already owns the same push toggle).
- Regression test: `Notifications` is available on web, desktop, iOS, and Android with every remote flag off.
- `docs/AGENT_GUIDE/surfaces.md` drops the flag-off fallback wording.

The PostHog flag itself is now dead server-side and can be archived.

## How it was found

_not recorded_

## Prevention

- `bunx vitest run` on the settings suites (settingsTabsAvailability, settingsTabsConfig, settings-search, SettingsState, MobileSettingsSheet): 42 passed. The new cases fail against the previous gate and pass after the change.
- `just check` (biome / oxlint / ast-grep) and `bun run check` (schemas + tsc): clean.
- Browser walkthrough against the local Cloud stack: Personal nav lists Account, Appearance, **Notifications**, Keyboard shortcuts, Usage, Billing, Mobile App; the Account Profile card has no Notifications row; `/app/settings/notifications` renders Delivery → Inbox / Desktop notifications / Email digest.

[Account page with Notifications in the Personal nav and no Notifications row in the Profile card](https://cursor.com/agents/bc-0c1915b4-817a-4a8d-92e5-339cb660a01a/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fsettings-account-page.png)

[Notifications settings page](https://cursor.com/agents/bc-0c1915b4-817a-4a8d-92e5-339cb660a01a/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fsettings-notifications-page.png)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-0c1915b4-817a-4a8d-92e5-339cb660a01a?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-0c1915b4-817a-4a8d-92e5-339cb660a01a&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
