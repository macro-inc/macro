---
pr: 1457
title: "fix(crm): label the visibility button in New contact and New company"
date: 2026-12-14
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/views/create-contact.test.tsx"
  - "apps/web/src/features/crm/views/create-contact.tsx"
  - "apps/web/src/features/crm/views/create-visibility-menu.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm-record.ts"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/web/tests/ui/database/company-select.browser.e2e.ts"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-14-pr1457-label-the-visibility-button-in-new-contact-and-new-company.md"
severity: user-facing
source: written
---

# fix(crm): label the visibility button in New contact and New company

[#1457](https://github.com/macro-inc/macro-internal/pull/1457).

## Symptom

New contact and New company showed their visibility control as just "Team"
or "Just me", which read like a team picker. On desktop, after that menu had
been open, or after Tab onto the button, a click outside the dialog only hid
the button's "Who can see this" tooltip; a second click closed the dialog.
New contact's Role and LinkedIn fields also paired the field name with an
example ("Role, like Owner").

## Root cause

What the button set lived only in its tooltip and accessible name. Kobalte
opens a trigger's tooltip as soon as the trigger takes focus, and focus
returns to the trigger when its menu closes. The tooltip content is a
dismissable layer, and the Dialog acts on an outside press only while it is
the top layer, so the tooltip took the first click.

## Fix

The button reads "Who can see this:" before the choice, as task property
pills put the property's name before its value. Its tooltip and the menu's
heading only repeated that, so both come off, which leaves no layer above
the dialog. A failed company read shows "Try again" after the label, so the
button fits a 390 px phone sheet. The placeholders read "Role" and
"LinkedIn".

## How it was found

A desktop walk of New contact: the outside click after using the menu left
the dialog open. Tracing which layer handled the press pointed at the
trigger's tooltip.

## Prevention

The company-select browser test now checks on desktop that one click above
the dialog closes it after the menu closes by a click outside, a pick and
Escape, and after Tab onto the button. Each case fails with the old trigger.
`tooltip_similarity.py` already rejects a tooltip that repeats its trigger's
text.

## Prior art

- #1195 (`2026-12-12-pr1195-…-close-new-records-with-one-escape.md`): these
  dialogs' Close tooltip took the first Escape the same way; it was dropped
  because it repeated its label.
- macro-inc/macro #13696: a held-open tooltip swallowed a dialog's Escape;
  the fix taught Tooltip to hide on Escape, not on an outside press.
- #1424: refuses New contact's sheet dismissal while its list or menu is
  open; it does not cover a tooltip.
- #994: removed tooltips that repeat what their control says.
