---
pr: 1072
title: "fix(email): rank Mail suggestions by who you email on desktop and mobile"
date: 2026-12-11
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/contacts/directory.ts"
  - "apps/web/src/lib/queries/contacts/directory-list.ts"
  - "apps/web/src/lib/queries/contacts/directory-query.ts"
  - "apps/web/src/lib/queries/contacts/lookup.ts"
  - "apps/web/src/lib/queries/contacts/recipient-window.ts"
  - "apps/web/src/lib/queries/contacts/directory.test.ts"
  - "apps/web/src/lib/queries/contacts/email-recipient-window.test.ts"
  - "postmortems/2026/2026-12-11-pr1072-rank-recipient-suggestions-by-who-you-email-on-native-apps.md"
severity: user-facing
source: written
---

# fix(email): rank Mail suggestions by who you email on desktop and mobile

[#1072](https://github.com/macro-inc/macro-internal/pull/1072).

## Symptom

On the desktop and mobile apps, the Mail composer's To, Cc and Bcc
suggestions listed name matches alphabetically, with ties broken by
address. The person the viewer emails most could sit below dozens of
namesakes, or be missing when the typed letters matched only the start of
their address.

## Root cause

Sent-mail frecency and local-part matching rank in the on-device people
cache from people policy 9 (#250). Native apps compile that cache in, and
every installed desktop, iOS and Android build is still on policy 8 or
older. The over-the-air web bundle correctly withholds the policy 9 fields
from those hosts and keeps their window local, because "windows differ only
in order". But for a Mail search that order is the whole feature: a policy
8 host ranks by name tier and address, and the client-side correspondence
ranking that `orderServerPage` applies ran only on server-fallback pages.

## Fix

When a host below policy 9 answers the first page of a typed Mail search,
`readContactDirectory` also reads the viewer's scored recipients and
teammates from the local cache by key: the server path's capped lookup
(`selectNamedLookupIds`), then the rest of both lists in a second read, at
most 1,000 IDs. It adds the ones the text names to the host's rows with
`listNamedFirst` and returns the page with `named`. The list then ranks it
with the same blended email frecency, DM and teammate rule as a server page,
which is already tested for parity with cache-core. The read starts beside
the search once the host's policy is known, and a read that fails or takes
more than 2 s past the host's page leaves the host's rows, as on the server
path. A policy 9 host's page is returned as the host ranked it, so nothing
is ranked twice, and browsing and later pages are unchanged.

## How it was found

A user report, confirmed with production traces showing every native
client's contact reads on policy 8 or older, and a local reproduction on
5,000 contacts in which the policy 8 ranker lists name-sorted strangers and
the policy 9 ranker lists the most-emailed contact first.

## Prevention

`directory.test.ts` drives native policies 5 to 8 through
`readByNativeHost` and asserts that the most-emailed contact, named only by
an address prefix, is read by key and named first, while a policy 9 page
is left alone; further cases cover the late read, the second read past the
teammate share and the early start. `email-recipient-window.test.ts` runs
the real reader and the Mail recipient source against a policy 8 host and
asserts the visible order, and measures the keyed reads as scored
recipients grow. They fail without the fix.

## Prior art

- #250: introduced policy 9 ranking and froze the policy 5 to 8 request
  contracts; it treated old native hosts as differing only in order.
- #474: version skew across the people policy; old hosts fall back without
  the new fields.
- #402: keep the relationship order of the window, never re-sort it by name.
- #11184: policy 6 hosts' older answers stay accepted.
- #11705: server-fallback pages were unranked; added `namedBy` ranking on the
  first page, which this fix reuses.
- #8217: over-the-air bundles running on older native builds.
- #405: older native builds can't fix themselves, so the fix has to ship in
  the web bundle.
