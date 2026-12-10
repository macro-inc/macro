---
pr: 476
title: "fix(crm): fix sharing rule format, parse errors, and stopping state"
date: 2026-12-09
area: "crm"
crates:
  - "crm_inbound"
  - "backend_integration_tests"
  - "web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/primitives/email-policy-settings.test.ts"
  - "apps/web/src/features/crm/primitives/email-policy-settings.ts"
  - "apps/web/src/features/crm/views/email-policy-pages.test.tsx"
  - "apps/web/src/features/crm/views/email-policy-pages.tsx"
  - "apps/web/src/features/crm/views/email-privacy.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-email-policy.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-email-policy.ts"
  - "apps/web/tests/functional/crm-email-privacy.spec.ts"
  - "apps/web/tests/functional/crm-email-privacy/fixture.tsx"
  - "crates/databases/crm/inbound/src/axum_router/email_policy.rs"
  - "crates/testing/backend_integration_tests/tests/crm/http/email_policy.rs"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: written
---

# fix(crm): fix sharing rule format, parse errors, and stopping state

[#476](https://github.com/macro-inc/macro-internal/pull/476).

## Symptom

In CRM email sharing settings, the **Rule format** page omitted the `kind` tag from all five selector examples, and submitting a rule written as shown displayed the raw text `HTTP error! status: 422` above the editor instead of explaining what failed. Separately, pressing **Stop sharing my emails** immediately flipped the contribution row to **Primary mailbox · Sharing off** and hid the button while **Change** and **History** remained disabled with no progress indicator for 20–30 seconds until the refresh settled and **Email sharing stopped** opened.

## Root cause

`EmailPolicyPages` (`format` page) rendered shorthand labels (`domain: domain`) rather than the JSON selector objects `EmailInclusionRule` (`#[serde(tag = "kind", deny_unknown_fields)]`) requires, and `validate_handler` in `crates/databases/crm/inbound/src/axum_router/email_policy.rs` used bare `Json<EmailRuleSet>` so Axum returned a plain-text 422 that `emailPolicyError` turned into `HTTP error! status: 422`. In the stop flow, `createEmailPrivacyMutation` updated the privacy cache and invalidated `crmKeys._def` (which immediately refetched `GET /crm/email-privacy/policy` as `enabled: false`) while `mutationFn` was still awaiting active Soup and CRM query refreshes before `onSuccess` ran.

## Fix

Updated the **Rule format** page and `en/crm.ts` copy to display all five JSON selector objects with their `kind` field. Changed `validate_handler` to accept `Result<Json<EmailRuleSet>, JsonRejection>` and map JSON parse/deserialization rejections to the same 400 JSON `ErrorResponse { message }` returned for other invalid rules, with a 422 fallback in `emailPolicyError` for rolling deploys. Added `stopping` and `stoppingFrom` state to `createEmailPolicySettings` (and `stopping` to `LegacyEmailPrivacySettings`) so the row shows **Stopping sharing…** and the button stays disabled as **Stopping…** across mid-refresh policy refetches, only reading **Sharing off** after confirmation and restoring the active mode on failure.

## How it was found

Verification walk of CRM email-sharing settings on desktop and 390x844 phone widths.

## Prevention

Added an HTTP integration test in `crates/testing/backend_integration_tests/tests/crm/http/email_policy.rs`, a plain-text 422 fallback unit test in `apps/web/src/lib/service-clients/service-storage/crm-email-policy.test.ts`, stop-state transitions in `apps/web/src/features/crm/primitives/email-policy-settings.test.ts` and `email-policy-pages.test.tsx`, and desktop/390x844 Playwright tests in `apps/web/tests/functional/crm-email-privacy.spec.ts`.

## Prior art

- [#14949](https://github.com/macro-inc/macro/pull/14949) `postmortems/2026/2026-12-08-pr14949-mark-current-email-sharing-option-and-group-archived-blocked-domains.md`: introduced `emailSharingMode` and the **Current** badge on **Change email sharing** plus the `crm-email-privacy` functional Playwright suite.
- [#13525](https://github.com/macro-inc/macro/pull/13525): added `beginStop`/`endStop` and `writing` to `createEmailPolicySettings` so a mid-refresh `GET /policy` refetch does not trigger a false conflict warning during an own write.
- [#13348](https://github.com/macro-inc/macro/pull/13348) `postmortems/2026/2026-12-03-pr13348-record-stop-sharing-from-settings-in-the-sharing.md`: aligned `PUT /crm/email-privacy` withdrawal audit events with the selective policy API.
