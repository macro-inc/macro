---
pr: 562
title: "fix(crm): close only the top dialog on Escape over Show details on a tablet"
date: 2026-12-10
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/crm/components/contact-company-property.tsx"
  - "apps/web/src/features/crm/components/contact-email-property.tsx"
  - "apps/web/src/features/crm/components/dialog-escape.tsx"
  - "apps/web/src/features/crm/components/return-focus.ts"
  - "apps/web/src/features/crm/views/crm-settings.tsx"
  - "apps/web/src/features/crm/views/email-privacy.tsx"
  - "apps/web/src/features/crm/views/pipeline.tsx"
  - "apps/web/tests/functional/crm-contact-email.spec.ts"
  - "apps/web/tests/functional/crm-contact-email/fixture.tsx"
  - "apps/web/tests/functional/crm-contact-email/index.html"
  - "apps/web/tests/functional/crm-email-privacy.spec.ts"
  - "apps/web/tests/functional/crm-email-privacy/fixture.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr562-close-only-the-top-dialog-on-escape-over-show-details-on-a-tablet.md"
severity: user-facing
source: written
---

# fix(crm): close only the top dialog on Escape over Show details on a tablet

[#562](https://github.com/macro-inc/macro-internal/pull/562).

## Symptom

On a touch tablet, Escape in a record dialog opened from Show details closed the Show details sheet as well, and focus landed on the sheet rather than the button that opened the dialog. This affected the email and domain editor, the company dialog and Email contribution settings. In the company dialog, Escape did nothing on any device while focus was on Remove company.

## Root cause

The shared Dialog renders a Kobalte dialog everywhere except phones. On a tablet that put a Kobalte layer over the Show details sheet, which is a Corvu drawer. The two libraries keep separate layer stacks, and each closes its own top layer from its own document keydown listener, so one Escape closed one layer in each. Kobalte also gives focus back to its trigger, which these dialogs (opened from state) don't have. Separately, the company dialog's footer stopped every key from propagating, including Escape.

## Fix

A CRM `DialogEscape` wrapper takes an Escape pressed in the dialog that nothing inside it handled. It does this through Solid's delegated handler, which follows the portal back to the wrapper and was registered before either library's listener. The wrapper marks the key handled, closes only that dialog, and returns focus to whatever had it when the dialog opened. An Escape in a layer stacked on the dialog is left to that layer. On phones, where the dialog is a drawer in the sheet's own stack, the wrapper stands aside. The company dialog's footer now lets Escape through, as the role editor's does.

## How it was found

Found by using Show details on a touch tablet. Reproduced in the contact email and email privacy fixtures at 820px touch.

## Prevention

- Phone and tablet functional cases for each dialog opened from Show details. They check that Escape closes only that dialog, focus returns to its opener, and the sheet stays open.
- A case with a confirmation stacked on Email contribution settings, which catches an Escape that closes more than the top layer.
- A viewport meta tag in the contact email fixture, so its phone cases lay out at phone width.

A shared drawer change that would make the CRM guard unnecessary is tracked separately.

## Prior art

- [#14774](https://github.com/macro-inc/macro/pull/14774) (`postmortems/2026/2026-12-08-pr14774-return-focus-to-calendar-settings-menu-after-turn-off-confirmation.md`): a dialog opened without a Kobalte trigger needs an explicit target to return focus to.
- [#14290](https://github.com/macro-inc/macro/pull/14290): Escape reached a handler beneath a drawer. The top layer must own Escape.
- [#13783](https://github.com/macro-inc/macro/pull/13783): one layer closes per Escape. The inner layer handles the key first.
- [#11080](https://github.com/macro-inc/macro/pull/11080): a synthetic Escape dismissed a newly opened layer. Let the owning layer close itself.
- [#6975](https://github.com/macro-inc/macro/pull/6975): the same MobileDrawer and Kobalte layering seam, for outside taps.
- [#9638](https://github.com/macro-inc/macro/pull/9638): added the company dialog footer's key guard that swallowed Escape.
