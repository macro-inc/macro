---
pr: 1282
title: "fix(github): stop marking the unlinked GitHub status check as a failed request"
date: 2026-12-12
area: "github"
crates: []
paths:
  - "apps/web/src/lib/service-clients/service-auth/client.ts"
  - "apps/web/src/lib/service-clients/service-auth/client.test.ts"
  - "postmortems/2026/2026-12-12-pr1282-stop-marking-the-unlinked-github-status-check-as-a-failed-request.md"
severity: internal
source: written
---

# fix(github): stop marking the unlinked GitHub status check as a failed request

[#1282](https://github.com/macro-inc/macro-internal/pull/1282), opened 2026-12-12.

## Symptom

Production web traces showed about 2.5k error spans a day on
`GET /auth/link/github/status`, all 404s: one for every status check by a
user who never linked GitHub.

## Root cause

The auth service answers "not linked" with 404 by contract, and #7888 made
the server stop logging it. The web client's `safeFetch` span marks every
non-OK response as failed unless the call lists the status in
`trace.expectedStatusCodes`; `checkGithubLinkStatus` listed none.

## Fix

`checkGithubLinkStatus` declares 404 and 428 (reauthentication required) as
expected, so the span records them as answers. The endpoint is unchanged,
so shipped desktop and mobile builds keep reading the same responses.

## How it was found

Production error-span counts per route in Datadog.

## Prevention

`client.test.ts` ("GitHub link status") checks that 404 and 428 are expected
by the span while 401 and 500 still fail it.

## Prior art

- [#7888](https://github.com/macro-inc/macro/pull/7888): fixed the server side of the same 404 (error logs); the client span was left marking it.
- [#8329](https://github.com/macro-inc/macro/pull/8329): kept GitHub status failures from refreshing auth; same endpoint, different symptom.
