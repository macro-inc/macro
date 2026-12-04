---
pr: 12163
title: "fix(email): keep a tab's Mail filters when its view mounts again"
date: 2026-11-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/email-search-navigation.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/email-view/persistence.test.ts"
  - "apps/web/src/features/email-view/persistence.ts"
severity: user-facing
source: backfilled
---

# fix(email): keep a tab's Mail filters when its view mounts again

[#12163](https://github.com/macro-inc/macro/pull/12163), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

A filter set in Mail in one browser tab was gone later, after Mail was opened in a second tab of the same profile, with no one touching the first tab.

The second tab had loaded a newer web build. When a newer build takes over the browser's local cache, an older tab falls back to the network and retires its queries, sign-in included. Its route views unmount, then mount again in the same split entry once sign-in is back. The split layout and its router entries survive.

On that remount, Mail restored its tab and filters from the user-level copy in localStorage, which every tab of the profile writes. The second tab had just written it as All mail with no filters. Mail's split entry would have held the first tab's own state, but the split manager records an entry only before a navigation leaves it, so it held nothing. The first tab's URL tab (Inbox) then differed from the restored tab (All), which resets the filters to Inbox's own.

## Fix

Mail now records its own split entry, as Agents (the composer draft) and CRM (the list's scroll) already do for state that has to survive an unmount within the entry. `createEntryRecorder` in `persistence.ts` calls `captureEntryState()`:

- on every change to what the entry keeps (the `email.view` and inbox-key projections, search included);
- whenever the pane's router entry changes, which covers the entry the view mounts in and every entry it pushes while it stays mounted: a thread opened or closed, a tab or saved view chosen, Back and Forward. The entry id is memoized, so a rewrite of the same entry doesn't record again.

A remount within the entry then restores the tab's own state, which matches its URL, so nothing resets.

The `email.view` restore also starts from every inbox (or the alias's inbox), and the inbox key, always recorded alongside it, puts back a chosen inbox. "Every inbox" is stored in the entry as nothing, so without this another tab's inbox choice came back through the shared copy.

```
remount in the same entry
  before: user-level copy (another tab's) -> entry (empty)      -> URL tab differs -> filters reset
  after:  user-level copy (another tab's) -> entry (this tab's) -> URL tab matches -> filters kept
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/email-search-navigation.test.tsx`
- `apps/web/src/features/email-view/email-view-context.test.tsx`
- `apps/web/src/features/email-view/persistence.test.ts`

## Prior art

_not recorded_
