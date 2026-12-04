---
pr: 8008
title: "fix(settings): render App Store as plain text on Mobile App page"
date: 2026-10-13
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/MobileApp.tsx"
severity: user-facing
source: backfilled
---

# fix(settings): render App Store as plain text on Mobile App page

[#8008](https://github.com/macro-inc/macro/pull/8008), merged 2026-10-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On the Mobile App page in Settings, the caption under the QR code read "Download on the **App Store**", where "App Store" was an anchor to the iOS App Store listing. It is now plain text.

The QR code on the same card is already the way to reach the store from this page, so the caption only needs to label it.

## How it was found

_not recorded_

## Prevention

`just check` passes (biome, oxlint, ast-grep) on the changed file.

Exercised in a browser against the local Cloud stack at `localhost:3000/app/settings/mobile-app`: the text renders in normal ink color on two lines, does not underline on hover, the cursor stays an arrow, no URL shows in the status bar, and clicking it does nothing. `document.querySelectorAll('a[href*="apps.apple.com"]').length` evaluates to `0` on the page.

[Mobile App settings page showing the QR code with plain-text ](https://cursor.com/agents/bc-0e030c4c-7801-40c5-b671-bd01a58dfa9d/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fmobile-app-settings.png)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-0e030c4c-7801-40c5-b671-bd01a58dfa9d?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-0e030c4c-7801-40c5-b671-bd01a58dfa9d&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
