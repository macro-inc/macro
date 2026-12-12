---
pr: 1251
title: "fix(desktop): stop asking for the Dock badge on builds that refuse it"
date: 2026-12-12
area: "desktop"
crates: []
paths:
  - "apps/web/src/components/app/useDockBadge.ts"
  - "apps/web/src/components/app/useDockBadge.test.ts"
  - "postmortems/2026/2026-12-12-pr1251-stop-asking-for-the-dock-badge-on-builds-that-refuse-it.md"
severity: internal
source: written
---

# fix(desktop): stop asking for the Dock badge on builds that refuse it

[#1251](https://github.com/macro-inc/macro-internal/pull/1251).

## Symptom

About 765 errors a week on the `dock-badge` surface, all from macOS desktop
builds 2026.1125.1 and 2026.1123.0: "Command plugin:window|set_badge_label
not allowed by ACL". Those users saw no badge either way.

## Root cause

The web bundle is loaded remotely, so it runs on native builds older than
itself. `useDockBadge` called `setBadgeLabel` on every unread change, and
builds made before the window capability `core:window:allow-set-badge-label`
refuse the command, so every call failed and `fireAndForget` reported it.

## Fix

On the first ACL refusal of `set_badge_label`, the hook remembers the badge
is unsupported for the session, stops calling it, and reports nothing. Other
failures are still reported.

## How it was found

Production error logs for the `dock-badge` surface, grouped by native version.

## Prevention

`useDockBadge.test.ts`: after an ACL refusal no further call is made and
nothing is reported; any other failure is still reported. A web feature that
calls a newly allowed native command must expect older builds to refuse it.

## Prior art

#13029 added the Dock badge and its capability without a fallback for older
builds. The graphql-cache Tauri host likewise keeps old-binary behaviour when
a newer command is unavailable (`tauri-host.ts`).
