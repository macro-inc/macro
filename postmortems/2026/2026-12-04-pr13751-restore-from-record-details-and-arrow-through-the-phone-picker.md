---
pr: 13751
title: "fix(crm): restore from Record details, and arrow through the phone picker"
date: 2026-12-04
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/components/record-visibility-action.tsx"
  - "apps/web/src/features/crm/components/record-tabs.tsx"
  - "apps/web/src/features/crm/views/contact-visibility-button.tsx"
  - "apps/web/src/features/crm/views/company-visibility-button.tsx"
  - "apps/web/src/features/crm/browser-test/archive/archive.browser.e2e.ts"
  - "apps/docs/product/crm.mdx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: written
---

# fix(crm): restore from Record details, and arrow through the phone picker

[#13751](https://github.com/macro-inc/macro/pull/13751), opened 2026-12-04.

## Symptom

An archived company or person could be restored only from Overview, with Restore beside its name. On Emails, Files or any other section, Record details showed nothing where Archive had been, so archiving there left no way back without switching to Overview. On phones, the section picker announced itself as a radio group, but the arrow keys did nothing and every section was its own Tab stop.

## Root cause

The details panel rendered its Archive control only while the record was visible (`hidden() === !!props.identity` in the contact and company buttons), on the assumption that Restore beside the name covers the archived state. That control sits in the Overview header, so it isn't on screen in other sections. The picker set `role="radiogroup"` and `role="radio"` on drawer items without the keyboard handling and roving tab index the role promises.

## Fix

The details control now renders in both states and reads Archive or Restore person or company. It remounts when the record flips, as the control beside the name already does, so its confirmation leaves with the old state. Kept mounted, the phone confirmation sheet could stall halfway through closing when its owner re-rendered. After a save, focus returns to the details control in the same sheet or split before the existing fallbacks. A change counts as pending only until the record shows it: the refresh of the lists afterwards could take many seconds on dev, and the flipped control would have sat disabled and unable to take focus. The picker gives the checked section the only Tab stop and moves focus with the arrow keys, Home and End; Enter or Space chooses, since choosing switches the section and closes the drawer. Tab stays on the focused section: the drawer's focus trap catches Tab only on the checked one, and on the preview Tab from a section the arrows reached went to the page behind the drawer.

## How it was found

Seen while walking #13703's keyboard focus fixes on a dev preview: after archiving with Emails open, the details panel was empty, and the phone picker ignored the arrow keys.

## Prevention

The CRM archive browser harness restores a person and a company from Record details on Emails by keyboard, checks that a person archived with their company is sent to the company from there, checks where focus lands after archiving from the details, holds the refresh after a save to check the flipped control is usable and focused before the lists catch up, and that pressing it then saves both changes and reports both, and walks the phone picker with arrows, Home, End, and Tab from both the checked section and one the arrows reached. They fail without the fix.

## Prior art

- #13703 (fix(crm): keep focus on the record after Archive or Restore): the focus rules the new control follows, and the walk that found this.
- #9572 (feat(crm): unify archive and restore controls): put Archive in the details panel and Restore beside the name.
