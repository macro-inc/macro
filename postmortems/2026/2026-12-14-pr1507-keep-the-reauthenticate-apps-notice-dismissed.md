---
pr: 1507
title: "fix(connections): keep the reauthenticate apps notice dismissed"
date: 2026-12-14
area: "connections"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/connections/outage-banner-notice.test.tsx"
  - "apps/web/src/features/settings/connections/outage-banner.tsx"
  - "apps/web/src/features/settings/connections/outage-dismissal.ts"
  - "apps/web/src/features/settings/connections/previous-apps-dismissal.test.ts"
  - "apps/web/src/features/settings/connections/previous-apps-dismissal.ts"
  - "postmortems/2026/2026-12-14-pr1507-keep-the-reauthenticate-apps-notice-dismissed.md"
severity: user-facing
source: written
---

# fix(connections): keep the reauthenticate apps notice dismissed

[#1507](https://github.com/macro-inc/macro-internal/pull/1507).

## Symptom

The "Reauthenticate apps from your previous setup" notice on Home, Agents and
agent sessions came back after the user dismissed it.

## Root cause

The dismissal was one localStorage id made of the joined app slugs, and
`useOutageDismissal` clears the stored id whenever the notice loads absent or
with another id. Settings → Integrations mounts the banner with
`previousApps={false}`, so there the notice loaded with no apps and cleared the
dismissal on every visit; reconnecting one app changed the joined id and showed
it again. It was also remembered on one device only.

## Fix

Each app the notice names is dismissed under its own prompt id
(`previous-app:<slug>`) in the server's prompt dismissals, mirrored in the
browser like the sidebar prompts. The notice shows while any listed app is not
dismissed, so a shrinking list stays hidden and only a new app shows it again.
Integrations no longer mounts the notice.

## How it was found

User report; code reading of `outage-banner.tsx` and `outage-dismissal.ts`.

## Prevention

`previous-apps-dismissal.test.ts` covers the visibility rule;
`outage-banner-notice.test.tsx` covers a visit to Integrations and a shrinking
list after a dismissal.

## Prior art

[#1031](https://github.com/macro-inc/macro-internal/pull/1031) moved the same
notice on phones; it did not touch dismissal. No earlier dismissal fix found.
