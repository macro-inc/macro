---
pr: 1134
title: "fix(crm): ask for a retry when private records can't be checked"
date: 2026-12-11
area: "crm"
crates:
  - "crm_core"
  - "crm_outbound"
  - "crm_inbound"
  - "apps/web"
paths:
  - "apps/web/src/features/crm/core/record-privacy.test.ts"
  - "apps/web/src/features/crm/core/record-privacy.ts"
  - "apps/web/src/features/crm/primitives/record-privacy.ts"
  - "apps/web/src/features/crm/views/contact-properties.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm-record.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-errors.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-errors.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/crmRecordVisibilityErrorResponse.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "apps/web/tests/functional/crm-record-privacy.spec.ts"
  - "apps/web/tests/functional/crm-record-unavailable/fixture.tsx"
  - "crates/databases/crm/core/src/auth/test.rs"
  - "crates/databases/crm/core/src/model.rs"
  - "crates/databases/crm/core/src/record_visibility.rs"
  - "crates/databases/crm/core/src/service.rs"
  - "crates/databases/crm/core/src/service/test.rs"
  - "crates/databases/crm/inbound/src/axum_router.rs"
  - "crates/databases/crm/inbound/src/axum_router/record_visibility.rs"
  - "crates/databases/crm/inbound/src/axum_router/set_contact_company.rs"
  - "crates/databases/crm/inbound/src/toolset.rs"
  - "crates/databases/crm/outbound/src/record_visibility.rs"
  - "crates/databases/crm/outbound/src/thread_exclusions/test.rs"
  - "crates/testing/backend_integration_tests/tests/crm/http/record_visibility.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "docs/agent-guide/crm.md"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "postmortems/2026/2026-12-11-pr1134-ask-for-a-retry-when-private-records-can-t-be-checked.md"
severity: user-facing
source: written
---

# fix(crm): ask for a retry when private records can't be checked

[#1134](https://github.com/macro-inc/macro-internal/pull/1134).

## Symptom

A record owner sometimes had a privacy change refused with "Private records
aren't available to you", although private records were on for them. Moving a
person to a private company could be refused the same way. Trying again a
moment later worked.

## Root cause

The CRM gate for private records read the flag through the document storage
service's PostHog client. That client gives up after 300 ms, with no retry or
cache. The gate mapped a failed read to "off". So a slow flag check refused a
change as unavailable, and a visibility read answered that the viewer could
not change visibility (`authoring: false`). The move check reads that answer
and refused the move.

## Fix

- The gate reads the flag once more after a failure. If the second read also
  fails, it answers `PrivateRecordsAvailabilityUnknown` instead of off. The
  span records the outcome (on, off or unknown) and the number of reads.
- A visibility change, and a visibility read, answer 503
  `private_records_availability_unknown` when the gate can't tell. A move or
  unlink only needs the gate when it changes who sees the person. Such a move
  answers the same 503 instead of "unavailable"; through the API, any other
  move goes through.
- The web reads the new code. A refused change says "Couldn't check whether
  private records are available. Try again." and keeps the control. A failed
  read shows the menu's existing "Couldn't load. Try again" item. The company
  picker reads the destination's visibility before a move, to ask before one
  that makes a person private or shares them. When that read can't check the
  rollout, it says the same "Try again" message before sending, since it can't
  tell a move that changes no one's visibility from one that does. Sending the
  move anyway could skip that question if the flag read recovered in between.
- Left for separate work: the shared flag client's timeout and lack of a
  cache.

## How it was found

A dev walk of private records. The service logged "failed to load private CRM
records flag" with PostHog request and body timeouts, one of them on a change
the owner made, which was refused as unavailable.

## Prevention

- `crm_outbound`'s gate tests check that one failed read is retried, that
  two give an unknown answer, and that an off answer is not read again.
- `crm_core` tests check that an unknown answer refuses a change, before the
  record is read, and a read with `PrivateRecordsAvailabilityUnknown`. A move
  that changes visibility asks for a retry, and one that doesn't goes through.
- An HTTP test in `backend_integration_tests` checks the 503 and its code on
  a read, a change and a move that would make a person private, that nothing
  is stored, and that a move changing no one's visibility still goes through.
- The browser spec checks that a change refused with the new code shows its
  message and keeps the control, and that the company picker asks to try again
  without sending a move whose visibility can't be checked. Both fail without
  the branch's web changes.

## Prior art

- [#561](https://github.com/macro-inc/macro-internal/pull/561)
  `postmortems/2026/2026-12-10-pr561-ask-for-a-retry-when-the-phone-rollout-flag-can-t-be-read.md`:
  the same 300 ms flag timeout made the phone rollout gate answer "off". This
  fix follows it: one more read, then a 503 "availability unknown".
- [#12514](https://github.com/macro-inc/macro/pull/12514)
  `postmortems/2026/2026-11-30-pr12514-fix-merge-sharing-notices-flag-refusals-and.md`:
  the merge gate treated a failed flag check as off, and introduced the unknown
  answer.
- [#9908](https://github.com/macro-inc/macro/pull/9908)
  `postmortems/2026/2026-11-05-pr9908-require-posthog-config-and-shorten-flag-timeout.md`:
  set the 300 ms timeout on purpose, so callers must tolerate an unknown answer.
- [#1117](https://github.com/macro-inc/macro-internal/pull/1117): the web
  half. The privacy control no longer hides itself on one off answer.
