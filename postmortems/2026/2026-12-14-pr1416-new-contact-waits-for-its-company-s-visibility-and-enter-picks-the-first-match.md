---
pr: 1416
title: "fix(crm): New contact waits for its company's visibility, and Enter picks the first match"
date: 2026-12-14
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/components/combobox-first-match.tsx"
  - "apps/web/src/features/crm/components/company-select.test.tsx"
  - "apps/web/src/features/crm/components/company-select.tsx"
  - "apps/web/src/features/crm/components/phone-country-picker-desktop.test.tsx"
  - "apps/web/src/features/crm/components/phone-country-picker-desktop.tsx"
  - "apps/web/src/features/crm/components/record-search.tsx"
  - "apps/web/src/features/crm/views/create-company.tsx"
  - "apps/web/src/features/crm/views/create-contact.test.tsx"
  - "apps/web/src/features/crm/views/create-contact.tsx"
  - "apps/web/src/features/crm/views/create-visibility-menu.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-14-pr1416-new-contact-waits-for-its-company-s-visibility-and-enter-picks-the-first-match.md"
severity: user-facing
source: written
---

# fix(crm): New contact waits for its company's visibility, and Enter picks the first match

[#1416](https://github.com/macro-inc/macro-internal/pull/1416).

## Symptom

In New contact, after picking a company kept to its creator (Just me), **Who
can see this** still said Team, and could be chosen, until the company's
visibility read answered. On dev one read took 13 s. A failed read left it on
Team. Separately, in New contact's company picker and the desktop phone
country list, typing until one option matched and pressing Enter picked
nothing; ArrowDown was needed first.

## Root cause

`companyPrivate()` in `create-contact.tsx` was
`answer()?.visibility === 'private'`, so "not read yet" and "read failed" both
fell through to the person's own choice, Team by default. A loading or failed
read was treated as an answer (web rule FE-52: a loading flag is not "off").
The pickers use Kobalte's Combobox, which clears the highlighted option after
every input change and never sets it again. Add deal's search and the time zone
picker set it back on a microtask; these two pickers never had that.

## Fix

The dialog derives one state from the company read: no say, checking, failed,
or private. The control shows a skeleton and won't open while checking. It
shows "Couldn’t load. Try again", which reads again, when the read failed. It
stays one button, so focus stays on it. The company read is keyed by the
company id (a memo). Add deal's first-row highlight and its input-method Enter
guard moved to `combobox-first-match.tsx`, and both pickers use them. A repeat
pick now closes the list.

## How it was found

A dev walk of the create dialogs as two teammates: the 13 s read was visible
in the control. The Enter gap turned up in the same walk's keyboard checks.

## Prevention

`create-contact.test.tsx` covers the checking and failed states, including
focus kept through a retry. The picker tests cover Enter on a lone match, the
arrows moving from the first match, a repeat pick, and the composing Enter.
Each new behaviour test fails on main.

## Prior art

- [#879](https://github.com/macro-inc/macro-internal/pull/879): the same Enter
  gap in the time zone picker. Set the first key on a microtask after Kobalte's
  clear, and skip an empty query.
- [#918](https://github.com/macro-inc/macro-internal/pull/918): Add deal's
  `HighlightFirstRow` and the input-method Enter guard, now shared.
- [#403](https://github.com/macro-inc/macro-internal/pull/403): re-highlight on
  every list change, and keep a row the person moved to.
- [#927](https://github.com/macro-inc/macro-internal/pull/927): the company
  picker's keyboard opening and Cmd/Ctrl+Enter pass-through, kept intact.
- [#1117](https://github.com/macro-inc/macro-internal/pull/1117) and
  [#1134](https://github.com/macro-inc/macro-internal/pull/1134): a failed
  visibility read must ask to retry, never guess.
- [#1223](https://github.com/macro-inc/macro-internal/pull/1223): keep focus in
  Who can see this while Try again reads.
