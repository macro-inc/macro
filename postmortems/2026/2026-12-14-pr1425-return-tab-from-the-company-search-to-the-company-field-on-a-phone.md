---
pr: 1425
title: "fix(crm): return Tab from the company search to the company field on a phone"
date: 2026-12-14
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/crm/components/company-select.tsx"
  - "apps/web/tests/ui/database/company-select.browser.e2e.ts"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-14-pr1425-return-tab-from-the-company-search-to-the-company-field-on-a-phone.md"
severity: user-facing
source: written
---

# fix(crm): return Tab from the company search to the company field on a phone

[#1425](https://github.com/macro-inc/macro-internal/pull/1425).

## Symptom

On a phone, with New contact's company list open, Tab from its search moved focus to Contact name, the sheet's first field, instead of back to the company field. Escape and a pick returned to the company field, and on desktop Tab did too.

## Root cause

The phone sheet's focus trap (solid-focus-trap, under Corvu's drawer) listens for Tab directly on the sheet's last focusable element and moves focus to its first. The company list is mounted at the end of the sheet, so its search box is that last element, and the trap's listener runs before Kobalte's delegated key handling. #1423 made the list leave focus wherever an outside interaction put it, so the trap's move to Contact name counted as focus leaving and stayed.

## Fix

The search row handles Tab and Shift+Tab in the capture phase, before the search box and the trap see the key. It cancels the key and closes the list, and the list's close returns focus to the company field.

## How it was found

The dev check of #1423 on a 390 px touch viewport: Tab with the list open landed on Contact name.

## Prevention

The database browser spec renders the picker inside the production `Dialog`, a drawer on a touch phone. It now waits the frames the trap takes to pick up a newly opened list before pressing Escape, Tab or Shift+Tab. The earlier spec pressed Tab within those frames, so the trap hadn't yet put its listener on the search box. With main's source the phone case fails.

## Prior art

- [#1423](https://github.com/macro-inc/macro-internal/pull/1423): the outside-interaction rule that caught the trap's focus move.
- [macro-inc/macro#14802](https://github.com/macro-inc/macro/pull/14802): the desktop phone-country picker also handles Tab in its own search. The company search handles it in the capture phase, so it runs before the sheet's trap.
- [#1177](https://github.com/macro-inc/macro-internal/pull/1177): Corvu's focus handling can override a component's own focus choice, so the component has to act before it.
