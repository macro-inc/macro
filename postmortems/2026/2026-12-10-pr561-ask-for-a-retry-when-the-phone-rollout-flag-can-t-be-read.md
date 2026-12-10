---
pr: 561
title: "fix(crm): ask for a retry when the phone rollout flag can't be read"
date: 2026-12-10
area: "crm"
crates:
  - "crm_core"
  - "crm_inbound"
  - "crm_outbound"
  - "apps/web"
paths:
  - "apps/web/src/lib/service-clients/service-storage/client.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-errors.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-errors.ts"
  - "crates/databases/crm/core/src/contact_phones.rs"
  - "crates/databases/crm/core/src/crm_csv.rs"
  - "crates/databases/crm/core/src/crm_transfer.rs"
  - "crates/databases/crm/core/src/model.rs"
  - "crates/databases/crm/core/src/service.rs"
  - "crates/databases/crm/inbound/src/axum_router.rs"
  - "crates/databases/crm/inbound/src/axum_router/contact_phones.rs"
  - "crates/databases/crm/inbound/src/toolset.rs"
  - "crates/databases/crm/outbound/src/phone_rollout.rs"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr561-ask-for-a-retry-when-the-phone-rollout-flag-can-t-be-read.md"
severity: user-facing
source: written
---

# fix(crm): ask for a retry when the phone rollout flag can't be read

[#561](https://github.com/macro-inc/macro-internal/pull/561), opened 2026-12-10.

## Symptom

Adding a phone number to a person sometimes failed with "This contact or
company is no longer available to edit." Pressing Save again worked. On dev, the
refused save's trace showed the phone rollout flag check taking 306 ms, followed
by a 403 from `PUT /crm/contacts/{id}/phones`.

## Root cause

Every phone write loads the `enable-crm-phone-numbers` flag from PostHog. The
document storage service builds its PostHog client with a 300 ms timeout, and
the adapter neither retries nor caches. `FlaggedContactPhones` turned any failed
load into "off", so a timed-out read refused the write as
`ContactPhonesUnavailable`. That answers with a bare 403, the same as lost
access, and the app shows the lost-record message for every 403. CSV planning
had the same gap: an unreadable flag quietly turned phone columns into pipeline
fields.

## Fix

- `FlaggedContactPhones` reads a failed flag once more. If it still can't be
  read, the gate answers `ContactPhonesAvailabilityUnknown`, not off, as the CRM
  merge gate answers `AvailabilityUnknown`.
- Phone writes refuse with that error, answered as 503. An agent or SDK CSV
  import with phone columns asks the same question before it creates anything,
  and an import without phone columns doesn't read the flag.
- The phone route's two rollout refusals carry a code, as merge's do
  (`contact_phones_unavailable` 403, `contact_phones_availability_unknown` 503).
  The app reads the code, so neither shows the lost-record message; both show
  "Could not save this change. Try again."
- The availability span records `outcome` (on, off, unknown) and `attempts`.

## How it was found

The flag check timed out once on dev during a phone save. The warning log and
the trace of the refused save pointed at the flag load.

## Prevention

- `phone_rollout_reads_a_failed_flag_again_before_refusing` (crm_outbound)
  feeds the gate a timed-out load followed by an answer, two failures, and an
  "off". It asserts the retry, the unknown answer, and that "off" isn't read
  twice.
- `phone_writes_ask_for_a_retry_when_the_rollout_cannot_be_read` (crm_core)
  checks that set, append and import all refuse with the unknown error.
- `csv_phone_columns_ask_for_a_retry_before_writing_when_the_rollout_is_unreadable`
  (crm_core) checks that nothing is created, and that a CSV without phone
  columns still imports.
- `phone_rollout_refusals_carry_a_code_the_app_can_tell_from_lost_access`
  (crm_inbound) and `crm-errors.test.ts` (web) check the codes on both sides,
  and that a lost-access 403 keeps no code.

## Prior art

- [#12514](https://github.com/macro-inc/macro/pull/12514)
  `postmortems/2026/2026-11-30-pr12514-fix-merge-sharing-notices-flag-refusals-and.md`:
  the merge gate treated a failed flag check as off. It was fixed with an
  unknown answer (503, `merge_availability_unknown`), which this change
  follows.
- [#182](https://github.com/macro-inc/macro-internal/pull/182)
  `postmortems/2026/2026-12-08-pr182-answer-a-pipedream-outage-as-503-and-say-so-when-connecting.md`:
  a dependency outage answered as 503 with its own message, not as a refusal.
- [#13727](https://github.com/macro-inc/macro/pull/13727)
  `postmortems/2026/2026-12-04-pr13727-send-a-guest-back-to-the-times-when-their-time-was-just-taken.md`:
  a refusal needs a code the client can map. A bare status loses why.
- [#13740](https://github.com/macro-inc/macro/pull/13740)
  `postmortems/2026/2026-12-04-pr13740-say-a-word-document-s-original-is-gone-when-it-can-t-open.md`:
  only a missing record should say the record is gone.
- [#11451](https://github.com/macro-inc/macro/pull/11451)
  `postmortems/2026/2026-11-19-pr11451-read-flags-off-not-loading-where-posthog-never.md`:
  the web flag reader never reports unknown. That is why the phone controls can
  show while the server's answer differs.
