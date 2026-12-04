---
pr: 12513
title: "fix(email): stop unfinished inbox connects from blocking new ones"
date: 2026-11-30
area: "email"
crates:
  - "authentication_service"
  - "docs"
  - "macro_db_client"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-280a7821544aca9879ee78cb288b8c9b8ca5f26bc8cad04db9605d512baeea68.json"
  - ".sqlx/query-41af021f57e71a4a22e03225508a34b7624ccb4ca5a62386fb28d6786ff6440f.json"
  - ".sqlx/query-47b7ebfc5594d1df4dff319a489c763b68e72d15acd05e093851789897569f9b.json"
  - ".sqlx/query-4b85e3304cf5b13096b7c3dcdbf80cf3051a1c1438b5d129876f2b4ced1dda22.json"
  - ".sqlx/query-8359ab1227236dd959fb4bd18d28cb1a24842afc20fc711f743e3551814d6509.json"
  - ".sqlx/query-8585906f3f1b0170c67ac7e8aa1b03e706dffdb73094830f4781526521447195.json"
  - ".sqlx/query-e7c25d876aa2a87f49d6d15408fdd1fd3cbcfd87ffb135bc4991f647d1a6a4fd.json"
  - "apps/docs/product/email.mdx"
  - "apps/web/src/features/auth/EmailAuth.tsx"
  - "apps/web/src/features/auth/tests/inbox-link-deep-link.test.tsx"
  - "apps/web/src/lib/analytics/app-events.ts"
  - "apps/web/src/lib/core/email-link/index.ts"
  - "apps/web/src/lib/core/email-link/native-link.test.ts"
  - "apps/web/src/lib/service-clients/service-auth/client.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/tooManyPendingLinksResponse.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "apps/web/src/lib/service-clients/service-auth/pending-links-refusal.test.ts"
  - "apps/web/src/lib/service-clients/service-auth/pending-links-refusal.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/settings.ts"
  - "crates/macro_db_client/src/in_progress_user_link.rs"
  - "crates/macro_db_client/src/in_progress_user_link/test.rs"
  - "docs/agent-guide/login.md"
  - "packages/sdk/generated/auth/index.ts"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/account_link_state.rs"
  - "services/authentication_service/src/account_link_state/test.rs"
  - "services/authentication_service/src/api/link.rs"
  - "services/authentication_service/src/api/link/gmail.rs"
  - "services/authentication_service/src/api/link/outlook.rs"
  - "services/authentication_service/src/api/link/outlook/test.rs"
  - "services/authentication_service/src/api/link/pending_links.rs"
  - "services/authentication_service/src/api/oauth2.rs"
  - "services/authentication_service/src/api/oauth2/test.rs"
  - "services/authentication_service/src/domain/microsoft.rs"
  - "services/authentication_service/src/outbound/google_identity_links/test.rs"
  - "services/authentication_service/src/outbound/microsoft/repository.rs"
  - "services/authentication_service/src/outbound/microsoft/repository/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): stop unfinished inbox connects from blocking new ones

[#12513](https://github.com/macro-inc/macro/pull/12513), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

Every Gmail or Outlook connect stores a pending attempt, removed when the provider sends the browser back. A consent page that is closed, or that stops on the provider's own page, never comes back, so its attempt counted against the connect cap for 24 hours even though it stops being usable after 10 minutes (Outlook) or an hour (Gmail). After a few abandoned Outlook sign-ins a person could not connect Outlook until the next day, and the error never said when.

The two providers also counted differently: Outlook refused at 5 attempts of any provider, refused ones included, while Gmail refused at 10 (a temporary raise for testing that was never put back) and skipped refused ones. With 5 to 9 pending attempts, Outlook said "Too many inbox connections in progress" while Gmail still connected.

## Fix

Both inbox inits now start their attempt through one function, `begin_inbox_link`, in one transaction under the per-user advisory lock Outlook already took:

```
lock owner ──► release this provider's attempts that never came back
           ──► cap check: the 5th newest counted attempt (24 h, not refused)?
                 yes ─► refuse, retry_at = its created_at + 24 h
                 no  ─► insert the new attempt
```

"Never came back" is an Outlook attempt not yet claimed by its callback, or a Google attempt with no linked address yet. Rows a callback holds locked are skipped (`SKIP LOCKED`), so a consent being completed at that moment is not released under it. Attempts that came back (being finished by `/email/init`, or waiting for their Google identity link to be released) are kept.

The trade-off: a person has at most one unfinished attempt per provider, so an older consent tab can no longer finish once a newer connect started. That tab now returns to the app with a clear "expired, connect again" instead of a raw error page. The cap still bounds what one account can hold (stored attempts, and consent links that work in any browser); repeated connects of one provider can no longer grow that set at all.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/auth/tests/inbox-link-deep-link.test.tsx`
- `apps/web/src/lib/core/email-link/native-link.test.ts`
- `apps/web/src/lib/service-clients/service-auth/pending-links-refusal.test.ts`
- `apps/web/tests/email-e2e/ledger/manifest/settings.ts`

## Prior art

_not recorded_
