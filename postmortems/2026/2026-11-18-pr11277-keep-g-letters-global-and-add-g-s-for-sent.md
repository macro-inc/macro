---
pr: 11277
title: "fix(hotkeys): keep g letters global and add g s for Sent"
date: 2026-11-18
area: "hotkeys"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/app-sidebar/go-to-leader.ts"
  - "apps/web/src/components/app/app-sidebar/sidebar-links.test.ts"
  - "apps/web/src/components/app/app-sidebar/sidebar.tsx"
  - "apps/web/src/features/command/useCommandItems.ts"
  - "apps/web/src/features/email-view/email-route.ts"
  - "apps/web/src/features/email-view/use-email-view-hotkeys.test.tsx"
  - "apps/web/src/features/email-view/use-email-view-hotkeys.ts"
  - "apps/web/src/features/settings/Shortcuts.tsx"
  - "apps/web/src/lib/core/hotkey/tokens.ts"
  - "apps/web/tests/email-e2e/ledger/derive.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/list.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ways-list2-tabs.spec.ts"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(hotkeys): keep g letters global and add g s for Sent

[#11277](https://github.com/macro-inc/macro/pull/11277), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

`g` then a letter went to different places depending on the focused view. While Email was focused it registered its own letters in the go-to scope at a higher priority, so `g t` opened Email's Sent tab instead of Tasks, `g e` opened Archived instead of Email, and so on for seven letters. Outside Email there was no key for Sent at all.

## Fix

One app-wide set of go-to letters, registered by `GoToHotkeys`, now wins in every view. A view may still add a letter the app doesn't use (a list's `g g` jumps to the top), but none shadows an app-wide one.

- Email no longer registers go-to letters (`use-email-view-hotkeys.ts`).
- `SidebarItem` gains an optional route `search`, built by `emailTabSearchUpdate` in Email's `email-route.ts`. Two links use it: `g e` opens Email on Signal, and the new `g s` opens Email on Sent. `navigateToSidebarView` passes the search to `openWithSplit` and skips resuming the view's last location for such a link, so the named tab is where you land (resuming could restore an open thread or a saved view on top of it).
- The shortcut sheet (`?`) and the command menu pick up `g s` from the registry. Settings › Shortcuts lists the app-wide letters in its Core section and drops Email's letter row. The navigation and email agent guides describe the new keys and that tab-naming go-to keys skip resume.
- Email e2e suite: `ways-list2-tabs.spec.ts` drops the per-tab letters and checks that `g s` opens Sent and that `g e` from Tasks lands on Signal after Email was left on Sent. In the ledger, AL-005 (Email's own letters) is removed and AL-912 covers the sidebar's new `sidebar.goTo.sent` token, proved with a break in the Sent link's handler.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/app-sidebar/sidebar-links.test.ts`
- `apps/web/src/features/email-view/use-email-view-hotkeys.test.tsx`
- `apps/web/tests/email-e2e/ledger/derive.ts`
- `apps/web/tests/email-e2e/ledger/manifest/list.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/ways-list2-tabs.spec.ts`

## Prior art

_not recorded_
