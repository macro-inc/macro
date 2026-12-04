---
pr: 8013
title: "fix(settings): only allow sidebar collapse at narrow widths"
date: 2026-10-13
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ViewShell.test.tsx"
  - "apps/web/src/components/view-shell/ViewShell.tsx"
  - "apps/web/src/features/settings/Settings.tsx"
  - "docs/AGENT_GUIDE/navigation.md"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(settings): only allow sidebar collapse at narrow widths

[#8013](https://github.com/macro-inc/macro/pull/8013), merged 2026-10-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Settings pages are unusable with their sidebar hidden, so the settings sidebar can now only collapse at narrow widths (below the shared 720px view-shell breakpoint).

- `ViewShell.Root` gets an `asidePinned` option. In wide layouts it keeps navigation docked, withholds the **Hide navigation** control and `Cmd .`, and ignores the saved "collapsed" preference. This reuses the wide-layout pin that `asideRequired` (Chat) already uses. Narrow layouts behave as before: the sidebar becomes an overlay that starts closed and opens from **Show navigation**. Unlike `asideRequired`, it does not open the overlay on its own.
- `Settings.tsx` passes `asidePinned`. Users who previously hid the settings sidebar get it back at desktop widths, and settings opened in a secondary split shows its sidebar too.
- Updated the settings and navigation sections of the app agent guide.

## How it was found

_not recorded_

## Prevention

- `bun run test -- src/components/view-shell/ViewShell.test.tsx`: all 48 tests pass. The two new `pinned navigation` tests fail against the old `ViewShell.tsx`.
- `just check` and `bun run type-check` pass.
- Browser check on the local Cursor Cloud stack:
  - Wide settings has no **Hide navigation** button, and `Ctrl .` leaves the sidebar docked.
  - Narrowing the settings split below 720px hides the sidebar without opening the overlay. **Show navigation** opens it, and the backdrop or the overlay's **Hide navigation** closes it.
  - Widening again re-docks the sidebar with no visual glitches.
  - Tasks still has **Hide navigation**.

[Wide settings: docked sidebar with no Hide navigation control](https://cursor.com/agents/bc-c9d2821b-3ea6-4e82-9030-5bc24e687088/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fsettings-wide-no-hide.png)
[Narrow settings split: sidebar hidden behind Show navigation](https://cursor.com/agents/bc-c9d2821b-3ea6-4e82-9030-5bc24e687088/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fsettings-narrow-show-navigation.png)
[Narrow settings split: navigation overlay open](https://cursor.com/agents/bc-c9d2821b-3ea6-4e82-9030-5bc24e687088/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fsettings-narrow-overlay-open.png)

Source: Valentina's feedback.

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-c9d2821b-3ea6-4e82-9030-5bc24e687088?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-c9d2821b-3ea6-4e82-9030-5bc24e687088&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
