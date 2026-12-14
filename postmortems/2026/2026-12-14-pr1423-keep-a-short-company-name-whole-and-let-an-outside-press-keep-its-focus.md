---
pr: 1423
title: "fix(crm): keep a short company name whole and let an outside press keep its focus"
date: 2026-12-14
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/crm/components/company-select.tsx"
  - "apps/web/tests/ui/database/company-select.browser.e2e.ts"
  - "apps/web/tests/ui/database/company-select.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-14-pr1423-keep-a-short-company-name-whole-and-let-an-outside-press-keep-its-focus.md"
severity: user-facing
source: written
---

# fix(crm): keep a short company name whole and let an outside press keep its focus

[#1423](https://github.com/macro-inc/macro-internal/pull/1423).

## Symptom

Two defects in New contact's company picker, and in Add contact in a contact pipeline, which uses the same picker:

- A short company name with a long website was cut off in the list's rows and in the chosen field. At 390 px a two-letter name showed 15 of its 23 px, beside a truncated website.
- With the list open, clicking or tapping another field closed the list and put focus back on the company field. The field just pressed needed a second click.

## Root cause

- Flex shrinks items in proportion to their width times their shrink factor. A long domain with `shrink-[2]` still took width from a short name, so the name truncated as soon as the row was short of room, however short the name.
- The menu's `onCloseAutoFocus` always moved focus to the trigger. It was added in #8847 (macro-inc/macro) so that a pick, which removes the focused search box, would not leave the phone sheet without focus. It ran after every close, including one caused by pressing another control.

## Fix

- The domain has no base width (`flex-1 basis-0`) and takes only the room the name leaves, aligned to the row's end. A name is cut only once its domain has no room left.
- The menu records an interaction outside it (`onInteractOutside`), which also covers touch, where focus moves before the press is reported. After one, the close leaves focus where it landed. A pick, Escape or Tab still return focus to the company field.

## How it was found

The dev check of #1422 at 390 px: measuring a short name beside a long website in the field and the list rows, and clicking the Email field while the list was open.

## Prevention

The database browser harness spec renders the picker in New contact's properties row and inside the production `Dialog`, which is a phone drawer on touch. It runs at 390 px with touch and at 1280 px. It checks a short name with a long domain in the field and the rows, and a long name whose domain gives way first. It checks focus after a press on another field, a press on blank space, Escape, Tab and a pick, with the dialog still open after each. On main, 5 of its 6 cases fail.

## Prior art

- [#14802](https://github.com/macro-inc/macro/pull/14802) (macro-inc/macro): the phone country picker records an outside interaction and skips its refocus after one. The same handler is used here.
- [#13780](https://github.com/macro-inc/macro/pull/13780) (macro-inc/macro) and [#1153](https://github.com/macro-inc/macro-internal/pull/1153): the label that must stay whole cannot be left to shrink ratios. Decide explicitly which part gives way first.
- [#1177](https://github.com/macro-inc/macro-internal/pull/1177) and [#6975](https://github.com/macro-inc/macro/pull/6975) (macro-inc/macro): on a phone an outside tap decides whether a sheet closes. This change only skips the refocus and never cancels the outside press, so the sheet's own dismissal is unchanged.
- [#1422](https://github.com/macro-inc/macro-internal/pull/1422): the earlier picker fix that gave the domain `shrink-[2]`, which this replaces.
