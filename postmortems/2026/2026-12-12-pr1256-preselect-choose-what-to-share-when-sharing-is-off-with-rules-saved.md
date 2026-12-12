---
pr: 1256
title: "fix(crm): preselect Choose what to share when sharing is off with rules saved"
date: 2026-12-12
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/core/email-share-picker.test.ts"
  - "apps/web/src/features/crm/core/email-share-picker.ts"
  - "apps/web/src/features/crm/views/email-share-dialog.tsx"
  - "apps/web/tests/functional/crm-email-privacy.spec.ts"
  - "apps/web/tests/functional/crm-email-privacy/fixture.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-12-pr1256-preselect-choose-what-to-share-when-sharing-is-off-with-rules-saved.md"
severity: user-facing
source: written
---

# fix(crm): preselect Choose what to share when sharing is off with rules saved

[#1256](https://github.com/macro-inc/macro-internal/pull/1256), opened 2026-12-12.

## Symptom

In selective email sharing, still behind its flag, a member who had stopped sharing with rules saved opened **Share your email with CRM** on **Share all mail**. The default ignored the rules they had picked. When the policy loaded after the dialog opened, as it does from the opt-in banner, the default could also flip from **Share all mail** to **Choose what to share** while focus stayed on the option that was no longer chosen.

## Root cause

- Step one's default followed only the sharing mode: **Choose what to share** while selected sharing was active, **Share all mail** otherwise. Stopping keeps the saved rules in the policy, and #1245 made the picker open on them in any mode, but step one still took a member with sharing off to all mail.
- The options rendered with a default before the policy had loaded. The default changed once the policy arrived, after the dialog's autofocus had already settled on the first option.

## Fix

- Step one preselects **Choose what to share** when sharing is off and domain or address rules are saved. `hasShareTargets` in `core/email-share-picker.ts` decides it, the same check the picker uses to open on saved rules.
- The options wait for the policy behind a skeleton, the way the picker step already does. When they arrive after the dialog opened, the chosen option takes focus on desktop, unless focus has left the dialog.

## How it was found

The independent review of #1245 noted that step one's default still followed the mode. A review of this fix's first version found the default flipping when the policy loaded late. That review also found that **Share all mail** from this state is refused by the server's legacy consent guard instead of sharing all mail. That defect is reported separately and is not changed here.

## Prevention

- `crm-email-privacy.spec.ts` covers step one starting on **Choose what to share** with sharing off and rules saved. It also covers a held policy: no options until it loads, then the chosen option checked and focused. Both specs failed before the change.
- `email-share-picker.test.ts` covers `hasShareTargets` counting only domain and address rules.

## Prior art

- [#1245](https://github.com/macro-inc/macro-internal/pull/1245) `postmortems/2026/2026-12-12-pr1245-start-the-share-picker-from-saved-rules-stop-offering-refused-entries-and-keep-focus-on-back.md`: split the rules the picker opens on from the rules shared now, so the picker starts from saved rules in any mode. This change makes step one's default agree with it.
- [#1165](https://github.com/macro-inc/macro-internal/pull/1165) (no postmortem): added step one with a default that follows the mode.
- [#925](https://github.com/macro-inc/macro-internal/pull/925) `postmortems/2026/2026-12-11-pr925-keep-keyboard-focus-in-add-deal-after-choosing-a-company.md`: moves focus after content changes inside a CRM dialog, in a microtask and not on touch devices. The focus move here follows it.
- [#1223](https://github.com/macro-inc/macro-internal/pull/1223) `postmortems/2026/2026-12-12-pr1223-keep-focus-in-who-can-see-this-while-try-again-reads.md`: content that arrives inside an open dialog keeps focus there.
