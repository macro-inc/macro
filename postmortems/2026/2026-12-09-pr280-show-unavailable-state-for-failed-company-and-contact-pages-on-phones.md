---
pr: 280
title: "fix(crm): show unavailable state for failed company and contact pages on phones"
date: 2026-12-09
area: "crm"
crates: []
paths:
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.tsx"
  - "apps/web/src/features/block-contact/component/ContactBlockAdapter.tsx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/components/record-error.tsx"
  - "apps/web/src/features/crm/crm-adapter.ts"
  - "apps/web/src/features/crm/crm-hosted-content.ts"
  - "apps/web/src/features/crm/crm-record-block.test.ts"
  - "apps/web/src/features/crm/crm-record-block.ts"
  - "apps/web/src/features/crm/queries/companies.ts"
  - "apps/web/src/features/crm/queries/record-detail-query.test.ts"
  - "apps/web/src/features/crm/queries/record-ready-gate.ts"
  - "apps/web/src/features/crm/views/company-detail.tsx"
  - "apps/web/src/features/crm/views/contact-detail.tsx"
  - "apps/web/src/features/crm/views/record-actions.tsx"
  - "apps/web/src/features/crm/views/record-detail.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm-record.ts"
  - "apps/web/tests/functional/crm-record-unavailable.spec.ts"
  - "apps/web/tests/functional/crm-record-unavailable/fixture.tsx"
  - "apps/web/tests/functional/crm-record-unavailable/index.html"
  - "apps/web/tests/functional/vite.config.ts"
severity: user-facing
source: written
---

# fix(crm): show unavailable state for failed company and contact pages on phones

[#280](https://github.com/macro-inc/macro-internal/pull/280).

## Symptom

Opening a company or contact link that the viewer cannot load (for example an archived company opened by a plain team member, or a missing record) on a phone left the page on its loading skeletons indefinitely (an empty header and detail pills). On desktop, the same link showed `"This company couldn’t be loaded."` (or `"This contact couldn’t be loaded."`) with `Try again` and a back action.

## Root cause

`app-middleware.ts` routes touch record URLs to standalone `CompanyBlockAdapter` and `ContactBlockAdapter` pages instead of `CrmRecordDetail`, and both block definitions intentionally return `ok({ id })` without fetching in `load()`. On desktop, `CrmRecordDetail` wrapped `<Company>` and `<Contact>` in `RecordContent`, which checked `!query.isError` and mounted an `ErrorBoundary` with `DetailError`. `CompanyContent` and `ContactContent` only gated team-level CRM access (`context.canAccess()`) and never gated `query.isError` / `contactQuery.isError` or wrapped `<RecordLayout>` in an `ErrorBoundary`, so `CompanyHeader`, `ContactHeader`, and section views stayed on `!record` loading skeletons after the record query settled in error.

## Fix

- Extracted a shared `RecordDetailError` component (`apps/web/src/features/crm/components/record-error.tsx`) with `role="alert"`, mobile top and bottom content inset padding, responsive action wrapping, and English i18n keys in `apps/web/src/lib/i18n/locales/en/crm-record.ts`.
- Replaced `CrmRecordDetail`'s private `DetailError` with `RecordDetailError`, added shared `hasRecordData`/`withReadyGate` (`queries/record-ready-gate.ts`) used by both `useCompanyQuery` (`queries/companies.ts`) and `createContactSource` (`crm-adapter.ts`), and added `ErrorBoundary` plus no-data load-error gates (`!(query.isError && !company())`, `!(contactQuery.isError && !contact())`, and matching `RecordContent` gating) so initial load failures and access/not-found refetch failures (`401`/`403`/`404`/`410`) show `RecordDetailError` and keep rejected snapshots hidden through subsequent transient retries until a read succeeds, while transient background refetch errors (network, 5xx, timeout) on non-rejected records keep already-loaded records visible.
- Added `crmListContent` (`crm-hosted-content.ts`) and `createRecordBackAction` (`crm-record-block.ts`), wired into `CompanyBlockAdapter` and `ContactBlockAdapter` so Back steps back in split history (`Go back`) when available and replaces cold deep links with Companies (`Back to Companies`) or People (`Back to People`).

## How it was found

Observed at a 390x844 touch viewport while verifying plain-member access to an archived company URL in a staging environment (MACRO-8775). The REST read settled with an authorization error while the phone page stayed on its loading skeletons indefinitely; inspecting `contact-detail.tsx` and `ContactBlockAdapter.tsx` confirmed the identical gap on person pages.

## Prevention

- Added pure unit tests in `apps/web/src/features/crm/crm-record-block.test.ts` covering `createRecordBackAction` for companies and contacts with and without split history and reactive history changes, and in `apps/web/src/features/crm/queries/record-detail-query.test.ts` verifying through the real `useCompanyQuery` and `withReadyGate(useContactQuery(...))` accessors that initial errors expose no record, transient background refetch errors preserve loaded records, and access/not-found refetch errors drop loaded records and keep them hidden across subsequent transient retry errors until a read succeeds.
- Added a CI-wired Playwright functional suite (`apps/web/tests/functional/crm-record-unavailable.spec.ts`) exercising both `<Company>` and `<Contact>` at a 390x844 touch viewport (with the app's viewport meta tag and CSS width assertion) through the real query accessors across pending skeletons, settled read failures, section switches while unavailable, cold-link vs history back navigation, retry recovery, transient refetch errors, and not-found refetch errors.

## Prior art

- [#12151](https://github.com/macro-inc/macro/pull/12151) `postmortems/2026/2026-11-25-pr12151-old-links-to-merged-records-keep-their-tab-and.md`: standalone company and contact block `load()` returns `ok({ id })` without fetching, so `BlockLoader` never catches record load failures.
- [#12159](https://github.com/macro-inc/macro/pull/12159) `postmortems/2026/2026-11-25-pr12159-open-a-record-tab-link-on-that-tab-on-phones.md`: touch record URLs redirect to standalone `/company/:id` and `/contact/:id` blocks, bypassing `CrmRecordDetail`.
- [#12550](https://github.com/macro-inc/macro/pull/12550) `postmortems/2026/2026-11-30-pr12550-scroll-record-discussion-links-to-their-message.md`: standalone phone record adapters drifted from `CrmRecordDetail` when wrapper behavior lived only in `record-detail.tsx`.
- [#13275](https://github.com/macro-inc/macro/pull/13275) `postmortems/2026/2026-12-03-pr13275-settle-the-agents-section-when-the-viewer-has-no.md`: gating loading skeletons solely on missing data without handling settled error states traps views on skeletons indefinitely.
- [#13700](https://github.com/macro-inc/macro/pull/13700) `postmortems/2026/2026-12-04-pr13700-name-a-file-in-home-s-and-touch-file-views-while-it-can-t-be-shown.md`: placing unavailable-state handling in only one host leaves touch detail hosts broken unless the shared detail view owns it.
- [#14905](https://github.com/macro-inc/macro/pull/14905) `postmortems/2026/2026-12-08-pr14905-resolve-archived-companies-for-admins-on-exact-id-soup-reads.md`: plain team members are refused archived CRM records on single-record reads and receive empty Soup results.
- Pattern: after splitting CRM records into desktop workspace routes (`CrmRecordDetail`) and standalone touch blocks (`CompanyBlockAdapter`, `ContactBlockAdapter`), error handling placed only in `record-detail.tsx` did not reach phones, leaving `!record` skeletons stuck when a read settled in error.
