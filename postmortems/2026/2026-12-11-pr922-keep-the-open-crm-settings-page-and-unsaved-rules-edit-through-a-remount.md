---
pr: 922
title: "fix(crm): keep the open settings page and unsaved rules edit through a remount"
date: 2026-12-11
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/crm-settings.tsx"
  - "apps/web/src/features/crm/settings-place.ts"
  - "apps/web/src/features/crm/settings-place.test.ts"
  - "apps/web/src/features/crm/context/settings-place.ts"
  - "apps/web/src/features/crm/primitives/email-policy-settings.ts"
  - "apps/web/src/features/crm/primitives/email-policy-settings.test.ts"
  - "apps/web/src/features/crm/views/crm-settings.tsx"
  - "apps/web/src/features/crm/views/email-privacy.tsx"
  - "apps/web/tests/functional/crm-email-privacy.spec.ts"
  - "apps/web/tests/functional/crm-email-privacy/fixture.tsx"
severity: user-facing
source: written
---

# fix(crm): keep the open settings page and unsaved rules edit through a remount

[#922](https://github.com/macro-inc/macro-internal/pull/922).

## Symptom

While someone edited sharing rules in CRM settings, the page sometimes jumped back to the CRM overview on its own, for example on Back from Rule format, and the unsaved rules edit was gone. It happened without any navigation of theirs.

## Root cause

The settings view was unmounted and mounted again. When a team company or contact becomes private, the team's CRM visibility revision rises. Another member's tab learns it at its next CRM access check (window focus, or a CRM response's revision header). The cache authority then counts the new revision as cleared storage and retires every query with scope `permission`. That includes user info, which is read again after a token refresh. While user info has no data, `withAuth` renders the route skeleton in place of every route view and then mounts them again. CRM settings held the open page, the chosen mailbox, the Trash removal page and the rules draft in component signals, so the new mount started on the overview with nothing.

## Fix

The settings route gives CRM settings a place on its split history entry's in-memory entry state (`createEntryPlace` in `features/crm/settings-place.ts`, over the split panel's entry-state captors). Keeping a value only updates memory. The layout reads the live values before it navigates away, and the place writes them once when the settings go away in place, which is what the remount reads. Leaving CRM for another settings tab forgets the place, because an in-place tab switch rewrites the same entry. The views keep the page, mailbox and Trash removal page there. The policy editor primitive keeps a changed, unsaved edit with the policy scope and token it started from, so a new mount in the same scope resumes the draft, and a change made elsewhere in the meantime still reads as a conflict. A revision page comes back as History, because its rules load when it opens, and the Stopped notice comes back as the overview. The phone settings sheet sits outside any split, gets no place, and starts over as before. The remount itself, in the shared auth and cache layer, is left to its own task.

## How it was found

A dev walk of the sharing-rules editor saw the page reset twice. It didn't reproduce by repeating the clicks. The session's console logs showed local-cache wipes at the moments of the resets. A CDP watcher then marked every node from the settings panel to the page heading. It caught a reset: a token refresh, a burst of identity and team reads, the route skeleton, then a full new settings subtree. Rewriting the tab's own CRM access proof to report a higher visibility revision, then firing the window's visibility change, reproduced it every time.

## Prevention

`settings-place.test.ts` covers a remount resuming the place, one write as a mount goes and none per change, and a switch to another settings tab forgetting it. `primitives/email-policy-settings.test.ts` covers an unsaved edit resuming in the next mount, still reading as stale after a change made elsewhere, an unchanged edit not being kept, and an edit being forgotten after a discard, a save, or in another mailbox. The `crm-email-privacy` functional spec remounts the real settings view on the rules editor and on Rule format, and checks the page and draft come back. The resume tests and the spec fail without the fix.

## Prior art

- [#14001](https://github.com/macro-inc/macro/pull/14001): the same trigger. A cache authority reset retired every query, including user info, and remounted the views; that fix stopped the spurious retirement, but a real visibility revision rise still retires.
- [#11975](https://github.com/macro-inc/macro/pull/11975): CRM record views lost their selected section on remount, and moved it to split entry state, the pattern used here.
- [#1840](https://github.com/macro-inc/macro/pull/1840): introduced `withAuth`, which defers authenticated views while user info is empty, the swap that remounts them.
