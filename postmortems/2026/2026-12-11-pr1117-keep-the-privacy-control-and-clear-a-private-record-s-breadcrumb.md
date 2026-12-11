---
pr: 1117
title: "fix(crm): keep the privacy control on a failed check and clear a private record's breadcrumb"
date: 2026-12-11
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/core/record.test.ts"
  - "apps/web/src/features/crm/core/record.ts"
  - "apps/web/src/features/crm/primitives/record-privacy.test.ts"
  - "apps/web/src/features/crm/primitives/record-privacy.ts"
  - "apps/web/src/features/crm/views/record-detail.tsx"
  - "apps/web/src/features/crm/views/record-privacy-menu.tsx"
  - "apps/web/tests/functional/crm-record-privacy.spec.ts"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-11-pr1117-keep-the-privacy-control-and-clear-a-private-record-s-breadcrumb.md"
severity: user-facing
source: written
---

# fix(crm): keep the privacy control on a failed check and clear a private record's breadcrumb

[#1117](https://github.com/macro-inc/macro-internal/pull/1117).

## Symptom

A record owner's "Who can see this" control sometimes vanished from the record
header and stayed gone until a reload. Separately, when the owner made a record
private while a teammate had it open, the teammate's view turned unavailable but
its breadcrumb kept the record's name.

## Root cause

- The control hid itself whenever one visibility read answered
  `authoring: false`, and for good after one change was refused as
  `private_records_unavailable`. The server gives both answers whenever its
  private-records flag check fails. The document storage service's PostHog
  client times out at 300 ms, with no retry or cache, and the CRM gate maps a
  failed load to "off". So one slow flag check looked like private records
  being off for the viewer.
- The breadcrumb's name fell back to the name the record was opened with
  whenever the record's read had no data. That included a read refused because
  the record was no longer the viewer's to see.

## Fix

- The web flag alone decides whether the control shows. A read answering off
  no longer hides it. A refused change still shows its message and leaves the
  control in place, so the next try can succeed.
- `recordTrailName` shows the generic Company or Contact label once the
  record's read fails with nothing to show. That is the same condition the
  record view uses for its unavailable state. A name the read still holds
  through a transient refresh failure stays.
- Left for separate work: the shared flag client's timeouts, and the CRM
  gate's mapping of a failed check to "off". The company-move check also
  refuses on a read answering off, and needs the gate fixed first.

## How it was found

A dev walk of private records. One of 74 repeated visibility reads answered
`authoring: false`, and the control disappeared. The service's warnings
("failed to load private CRM records flag") showed PostHog request and body
timeouts at those moments, one of them on a change the owner made. The same
walk saw the breadcrumb keep a private record's name.

## Prevention

- `crm-record-privacy.spec.ts` checks, for reads answering on and off, that a
  change refused as unavailable says so and keeps a working control. Both
  cases fail on the previous code, which hid the control in the view.
  `record-privacy.test.ts` covers the matching choice logic.
- `record.test.ts` checks that the breadcrumb drops the opened-with name once
  the read fails, and keeps a name a failed refresh still holds. Nothing
  renders the breadcrumb in a browser spec: the record fixture shows the record
  body without it.

## Prior art

- [#561](https://github.com/macro-inc/macro-internal/pull/561)
  `postmortems/2026/2026-12-10-pr561-ask-for-a-retry-when-the-phone-rollout-flag-can-t-be-read.md`:
  the same 300 ms flag timeout made the phone rollout gate answer "off". It was
  fixed in the gate with one more read and a 503 "availability unknown".
- [#12514](https://github.com/macro-inc/macro/pull/12514)
  `postmortems/2026/2026-11-30-pr12514-fix-merge-sharing-notices-flag-refusals-and.md`:
  the merge gate treated a failed flag check as off. That fix introduced the
  unknown answer #561 follows.
- [#9908](https://github.com/macro-inc/macro/pull/9908)
  `postmortems/2026/2026-11-05-pr9908-require-posthog-config-and-shorten-flag-timeout.md`:
  set the 300 ms timeout on purpose, so callers must tolerate an unknown answer.
- No earlier fix of a breadcrumb or title keeping a name after access was lost.
