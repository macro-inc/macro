---
pr: 14271
title: "fix(tags): load the tag picker inside its submenu"
date: 2026-12-06
area: "tags"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/tags/EntityTagSubmenu.tsx"
  - "apps/web/src/features/property/tags/EntityTagSubmenu.test.tsx"
  - "apps/web/src/features/property/tags/tag-picker-session.ts"
  - "apps/web/src/features/property/tags/browser-test/playwright.config.ts"
  - "apps/web/src/features/property/tags/browser-test/submenu-data.ts"
  - "apps/web/src/features/property/tags/browser-test/submenu.browser.e2e.ts"
  - "apps/web/src/features/property/tags/browser-test/submenu.html"
  - "apps/web/src/features/property/tags/browser-test/submenu.tsx"
  - "apps/web/justfile"
  - "apps/web/tests/email-e2e/README.md"
  - "apps/web/tests/email-e2e/ways-organise-title.spec.ts"
  - "apps/web/tests/email-e2e/states-list-long.spec.ts"
  - "apps/web/tests/email-e2e/states-settings-accounts.spec.ts"
  - "apps/web/tests/email-e2e/ways-thread-phone.spec.ts"
  - "apps/web/tests/email-e2e/harness/states-list.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/list.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/settings.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "postmortems/2026/2026-12-06-pr14271-load-the-tag-picker-inside-its-submenu.md"
severity: user-facing
source: written
---

# fix(tags): load the tag picker inside its submenu

[#14271](https://github.com/macro-inc/macro/pull/14271), merged 2026-12-06.

## Symptom

Opening Add tag in the menu after an open email thread's subject replaced
the thread with its loading skeleton while the picker loaded, and the menu
jumped to the window's top-left corner. Email end-to-end (browser) failed
on every main run since #14127, in "every way to tag a thread" and in three
tests that read loading text #14127 changed on purpose.

## Root cause

`EntityTagSubmenuOwner` reads the item's tags through `useDocTags`, whose
queries are pending the first time a picker opens for an item. The
submenu had no `Suspense` of its own, so the read suspended the nearest
boundary above the menu: the thread view's. Its fallback took the subject
the menu is anchored to off the page. The test already rested the pointer
on Add tag again for a menu that had moved; in the failing runs' traces,
since #14127, that closed the picker, the view showed its skeleton again
and the menu left the pointer, so the picker never stayed open.

## Fix

The submenu keeps one content element and loads the picker inside it,
behind a "Loading tags" skeleton, so the view and the menu stay where they
are and focus stays in the submenu. A picker dismissed while it loads runs
no effects, so it still holds the empty selection it started with: it now
writes the selection only when something was staged, and one tag add runs
at a time, since a repeated Enter no longer meets a saved picker. The
three tests that read the old loading text follow the Skeleton library's
states instead.

## How it was found

Failing main runs of Email end-to-end (browser), their traces, and a local
run of the test against bundles built before and after #14127.

## Prevention

`tags/browser-test/submenu.browser.e2e.ts` opens Add tag from a real menu
with the backend held. It fails without the submenu's own boundary (the
view shows its fallback), without the staged-only write (closing a picker
that is still loading removes the item's tag) and without the single add (a
second Enter adds a second tag). "every way to tag a thread" covers the
same menu after an email's subject. Both run in CI.

## Prior art

- [#423](https://github.com/macro-inc/macro/pull/423) postmortems/2025/2025-12-02-pr423-channel-going-blank-when-viewing-settings-modal.md: a panel with no boundary of its own blanked the view around it while it loaded; give the loading piece its own `Suspense`.
- [#6493](https://github.com/macro-inc/macro/pull/6493) postmortems/2026/2026-09-16-pr6493-gate-query-reads-until-ready.md: a read of a pending query's `.data` suspends the nearest boundary, however far up it is.
- [#8194](https://github.com/macro-inc/macro/pull/8194) postmortems/2026/2026-10-19-pr8194-keep-pr-mentions-from-suspending-the-composer.md: a small piece's pending read suspended the composer around it.
- Pattern: a small piece's first read suspends a large boundary above it; the piece needs its own boundary or gated reads.
