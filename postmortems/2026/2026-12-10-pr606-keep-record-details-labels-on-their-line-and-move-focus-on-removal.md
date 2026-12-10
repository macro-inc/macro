---
pr: 606
title: "fix(crm): line up Record details labels and move focus as soon as an address is removed"
date: 2026-12-10
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/views/record-details-section.tsx"
  - "apps/web/src/features/crm/components/contact-email-property.tsx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/tests/functional/crm-record-details-layout.spec.ts"
  - "apps/web/tests/functional/crm-record-unavailable/fixture.tsx"
  - "apps/web/tests/functional/crm-contact-email.spec.ts"
  - "apps/web/tests/functional/crm-contact-email/fixture.tsx"
  - "postmortems/2026/2026-12-10-pr606-keep-record-details-labels-on-their-line-and-move-focus-on-removal.md"
severity: user-facing
source: written
---

# fix(crm): line up Record details labels and move focus as soon as an address is removed

[#606](https://github.com/macro-inc/macro-internal/pull/606), opened 2026-12-10.

## Symptom

In a person's Record details, a refused change to Role or LinkedIn showed its
message under the value, and the row's label slid down to the middle of the
value and the message. After removing an email address from the keyboard, the
address disappeared but focus stayed on the page for about two and a half
seconds before it reached Add email.

## Root cause

Role and LinkedIn used `SidePanel.Row`, which centres the label against its
cell; the message grows the cell, so the label followed its middle. The Email,
Phone and Website rows already put the label on the first value line.

The email list moved focus only when the remove's mutation resolved. That
promise also waits for `editContact` to refresh the record's lists after the
contact's cache has already been updated, and the cache update is what removes
the row.

## Fix

Role and LinkedIn take the Email row's layout: the label sits at the top with
the value line's offset, and the value cell starts at the top.

The list watches the address being removed and moves focus to Add email when it
leaves the list, if focus has fallen to the page; the save itself is unchanged.
If the person has moved focus elsewhere by then, focus stays there, and the
end of the save no longer moves it. Add email shows as busy until the save
ends, since the list opens no editor while a change saves.

## How it was found

The dev check of the phone and LinkedIn field fixes, with a server refusal
forced and the email remove timed.

## Prevention

`crm-record-details-layout.spec.ts` refuses a Role and a LinkedIn remove in the
full contact page, in the mouse and touch layouts, and checks the label's text
sits on the value's line; it fails on main by 18px. Two email list tests hold
the list refresh after the address leaves: focus must reach Add email before
it ends, and must stay where the person moved it. Both fail on main.

## Prior art

- [#14782](https://github.com/macro-inc/macro/pull/14782)
  `postmortems/2026/2026-12-08-pr14782-align-phone-label-and-keep-edit-order.md`:
  the same centred label on the Phone row, fixed with the Email row's layout;
  Role and LinkedIn were added later with `SidePanel.Row`.
- [#11953](https://github.com/macro-inc/macro/pull/11953)
  `postmortems/2026/2026-11-23-pr11953-order-and-lay-out-record-panels-like-other-side.md`:
  moved Record details onto `SidePanel.Row`, so multi-line rows opt out of the
  centred label themselves.
- [#581](https://github.com/macro-inc/macro-internal/pull/581)
  `postmortems/2026/2026-12-10-pr581-keep-keyboard-focus-after-removing-a-phone-number.md`:
  moves focus to Add after a committed remove; this change moves it when the
  row leaves rather than when the save settles.
