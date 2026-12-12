---
pr: 1264
title: "fix(crm): share all mail after a stop with rules kept through the policy's enable_all"
date: 2026-12-12
area: "crm"
crates:
  - "apps/web"
  - "crm_outbound"
paths:
  - "apps/web/src/features/crm/views/email-share-dialog.tsx"
  - "apps/web/tests/functional/crm-email-privacy.spec.ts"
  - "apps/web/tests/functional/crm-email-privacy/fixture.tsx"
  - "crates/databases/crm/outbound/src/companies_repo/test/email_policy.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/email_privacy/interaction_parity.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/helpers.rs"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-12-pr1264-share-all-mail-after-a-stop-with-rules-kept-through-the-policys-enable-all.md"
severity: user-facing
source: written
---

# fix(crm): share all mail after a stop with rules kept through the policy's enable_all

[#1264](https://github.com/macro-inc/macro-internal/pull/1264), opened 2026-12-12.

## Symptom

In selective email sharing, still behind its flag, a member who had shared selected rules and then stopped could not switch to all mail. **Share all mail** in **Share your email with CRM** failed with a generic error, and sharing stayed off.

## Root cause

- A stop keeps the consent row at mode `selected` with its active rule revision; only `enabled` and `selected_enabled` go false. The web app reads that as sharing off.
- Step one sent the legacy privacy action `set_consent` with `enabled: true` whenever sharing was off. The repository's `SetConsent` arm sets only `enabled = TRUE`.
- The trigger `crm_email_consent_10_legacy` (migration `20261116164513`) refuses `enabled` with mode `selected`, so that legacy writers can't turn a selected grant into all mail without review. It raises 55000, which no layer maps, so the person saw a 500.
- The policy API's `enable_all`, which the Change page already uses, resets the mode and clears the revision, and was never tried from this state.

## Fix

- When the policy's mode is `selected`, step one's **Share all mail** sends `enable_all` with the policy token, through the same edit baseline as the active-selected case. `set_consent` remains for a policy that never had rules.
- Without rule authoring, `enable_all` is refused as well, so the button is disabled there.

## How it was found

The independent review of #1256 traced what **Share all mail** sends from this state. The repository test then reproduced the refusal before any client change.

## Prevention

- `stopped_selected_sharing_shares_all_mail_only_through_enable_all` in `companies_repo/test/email_policy.rs` saves selected rules and stops with `set_consent` false. It then asserts that `set_consent` true is refused with 55000 and the guard's message, and that `enable_all` through the policy service (token check, authoring gate, audit) shares all mail with the revision cleared.
- `crm-email-privacy.spec.ts` covers **Share all mail** from sharing off with rules saved. The fixture now refuses `set_consent` over a selected policy, as the server does, so the spec failed before the change.
- The service test gates and team receipt moved into the shared test helpers, so policy service tests in any repository test module can use them.

## Prior art

- [#1256](https://github.com/macro-inc/macro-internal/pull/1256) `postmortems/2026/2026-12-12-pr1256-preselect-choose-what-to-share-when-sharing-is-off-with-rules-saved.md`: made step one start on the saved rules in this state. Its review found this refusal.
- [#1245](https://github.com/macro-inc/macro-internal/pull/1245) `postmortems/2026/2026-12-12-pr1245-start-the-share-picker-from-saved-rules-stop-offering-refused-entries-and-keep-focus-on-back.md`: separated the rules the picker opens on from the rules shared now, the same off-with-rules state this change handles for all mail.
- [#520](https://github.com/macro-inc/macro-internal/pull/520) `postmortems/2026/2026-12-10-pr520-hide-the-saved-status-while-sharing-stops-and-name-rules-without-a-kind.md`: the stop flow that keeps the policy's mode and rules while the stop settles.
