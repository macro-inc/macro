---
pr: 14949
title: "fix(crm): mark current email sharing option and group archived blocked domains"
date: 2026-12-08
area: "crm"
crates:
  - "web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/core/email-policy.ts"
  - "apps/web/src/features/crm/core/email-privacy.ts"
  - "apps/web/src/features/crm/primitives/email-policy-settings.test.ts"
  - "apps/web/src/features/crm/views/email-policy-pages.test.tsx"
  - "apps/web/src/features/crm/views/email-policy-pages.tsx"
  - "apps/web/src/features/crm/views/email-privacy.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/web/tests/functional/crm-email-privacy.spec.ts"
  - "apps/web/tests/functional/crm-email-privacy/fixture.tsx"
  - "apps/web/tests/functional/crm-email-privacy/index.html"
  - "apps/web/tests/functional/vite.config.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: written
---

# fix(crm): mark current email sharing option and group archived blocked domains

[#14949](https://github.com/macro-inc/macro/pull/14949).

## Symptom

In CRM email sharing settings with selective contribution enabled, someone already sharing all eligible mail saw a **Sharing rules** card offering "Choose which email to share" and **Set up rules** plus **Preview counts**, and opening **Change** listed all options without marking the active one while still offering **Review and opt in** on **All eligible email**. In **Blocked domains**, every archived company's domain repeated the same two-sentence note under every row.

## Root cause

`SelectiveEmailPrivacy` always rendered the **Sharing rules** section with its empty-state setup prompt, **History**, and **Preview counts** regardless of the active sharing mode. `EmailPolicyPages` (`mode` page) never compared rows against the active mode, hid **Sharing off** when sharing was already off, and kept **Review and opt in** active in all-mail mode. `DomainBlocklist` attached `crm.privacyArchivedCompanyDomain` to every row's `description` instead of grouping archived-company domains under one note.

## Fix

Added `emailSharingMode` and `partitionBlockedDomains` helpers, updated `EmailPolicyPages` to mark the active mode with a **Current** badge and drop its action button while guarding opt-in review when already in all-mail mode, hid **Sharing rules** outside selected-by-rules mode while placing **History** on **Your email contribution** only when history exists or failed to load, and grouped archived companies' domains in `DomainBlocklist` under a single note while keeping **Open company** on each row.

## How it was found

User report while reviewing CRM email sharing settings and blocked domains on a team with archived companies.

## Prevention

Added `emailSharingMode` and `partitionBlockedDomains` unit tests in `apps/web/src/features/crm/primitives/email-policy-settings.test.ts`, component tests in `apps/web/src/features/crm/views/email-policy-pages.test.tsx`, and CI-wired Playwright functional tests in `apps/web/tests/functional/crm-email-privacy.spec.ts` covering all three modes, blocked-domain grouping, and 390x844 phone sheets.

## Prior art

- [#12081](https://github.com/macro-inc/macro/pull/12081) `postmortems/2026/2026-11-25-pr12081-put-email-sharing-beside-its-status-and-trim-the.md`: moved sharing controls beside mailbox status and trimmed repeated blacklist copy in `email-privacy.tsx`.
- [#12118](https://github.com/macro-inc/macro/pull/12118) `postmortems/2026/2026-11-25-pr12118-tidy-email-blacklist-rows-and-the-sharing-dialog.md`: hid unusable team-blacklist Remove buttons and kept long domains wrapping beside row actions.
- [#12144](https://github.com/macro-inc/macro/pull/12144): introduced **Open company** on archived-company blocked-domain rows along with the per-row archived note.
