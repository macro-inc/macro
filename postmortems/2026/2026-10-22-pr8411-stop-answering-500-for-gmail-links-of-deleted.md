---
pr: 8411
title: "fix(auth): stop answering 500 for Gmail links of deleted FusionAuth users"
date: 2026-10-22
area: "auth"
crates:
  - "authentication_service"
paths:
  - "Cargo.lock"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/Cargo.toml"
  - "services/authentication_service/src/api/internal.rs"
  - "services/authentication_service/src/api/internal/fusionauth_fixture.rs"
  - "services/authentication_service/src/api/internal/google_access_token.rs"
  - "services/authentication_service/src/api/internal/google_access_token/test.rs"
  - "services/authentication_service/src/api/internal/remove_link.rs"
  - "services/authentication_service/src/api/internal/remove_link/test.rs"
severity: user-facing
source: backfilled
---

# fix(auth): stop answering 500 for Gmail links of deleted FusionAuth users

[#8411](https://github.com/macro-inc/macro/pull/8411), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

When the FusionAuth user behind a Gmail link is deleted, FusionAuth answers `GET /api/identity-provider/link` with `400 {"fieldErrors":{"userId":[{"code":"[invalid]userId",…}]}}`. #8359 taught the FusionAuth client to report that as `UserDoesNotExist` (for the GitHub link status route). Two internal routes still turn it into a 500.

Prod, 2026-10-13 → 10-20 (Datadog, authentication-service). All 218 `[invalid]userId` answers for the Gmail identity provider come from these two routes, across 88 FusionAuth users:

- `GET /auth/internal/google_access_token`: 112 of its 332 500s fail at `get_links` (`google_access_token.rs:81`, 15 users). The email service sees a 500, treats it as transient, and keeps retrying. The other 220 are real Google refresh 500s and 503s at line 127; this PR doesn't change those.
- `DELETE /auth/internal/remove_link`: all 106 of its 500s (40% of its 266 calls, 87 users) are this case (`remove_link.rs:89`).

Prod still runs a build without #8359, so these currently log `Generic("unknown error")` plus `unexpected response from fusionauth` with the body above. Once #8359 ships, both routes receive `UserDoesNotExist` and, without this PR, still answer 500.

- [500s by route](https://us5.datadoghq.com/apm/traces?query=service%3Aauthentication-service%20env%3Aprod%20%40http.status_code%3A500&start=1791934200000&end=1792539000000&historicalData=true)
- [FusionAuth `[invalid]userId` bodies](https://us5.datadoghq.com/logs?query=service%3Aauthentication-service%20env%3Aprod%20%22unexpected%20response%20from%20fusionauth%22&from_ts=1791934200000&to_ts=1792539000000&live=false)

## Fix

- `google_access_token`: `UserDoesNotExist` from `get_links` gets the route's existing "no grant" 404, the same answer as a missing link with that email. The email service already maps a 404 to `needs_reauth` (`token_source.rs`) and stops treating it as transient. The three 404 sites now share `no_link_response`, the same shape as in #8225, so either PR rebases cleanly onto the other.
- `remove_link`: deleting a FusionAuth user deletes its links, so `UserDoesNotExist` from `get_links` becomes an empty link list, and the existing idempotent no-op returns 200. Its only caller (email inbox teardown) already treats removal as best effort. The handler body moved into `remove_link(&FusionAuthClient, …)` so it can be tested without an `ApiContext`. The no-op warning, which deleted users now reach, no longer logs the linked email address.
- Tests: `api/internal/fusionauth_fixture.rs` is a wiremock FusionAuth that answers like one whose user was deleted. Each handler gets one test against it. Both tests fail with 500 on `main`. `wiremock` is a new dev-dependency; the `xtask deps --check` output is unchanged.
- `services/authentication_service/AGENTS.md`: a gotcha saying routes should answer `UserDoesNotExist` with their "not linked" outcome, not a 500.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
