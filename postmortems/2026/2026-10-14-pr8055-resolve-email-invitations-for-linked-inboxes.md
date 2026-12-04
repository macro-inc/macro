---
pr: 8055
title: "fix(calendar): resolve email invitations for linked inboxes"
date: 2026-10-14
area: "calendar"
crates:
  - "calendar_events"
  - "sdk"
  - "web"
paths:
  - ".sqlx/query-106022b492e461a3d054a7d2644702cce52d382ca2e6c4026517718550a2ec76.json"
  - ".sqlx/query-23d9f97b2e79c6cb15fc6cf68e74c892f7e0d561597bd7aaac3b7cb8694a4522.json"
  - ".sqlx/query-45a15bd0b9e024f65078cdd068e299d891aa447153c2573dc26707879329690b.json"
  - ".sqlx/query-6d062758c6388cc69a012ed7b5b508486b4a71177b963cffcf24f223f4e8915f.json"
  - ".sqlx/query-ba85a555cb8071a8b7861176e6d983a96e4d2d347b6bcf38ab83f34521cc3f78.json"
  - ".sqlx/query-bce91baa6d1f4bf7cc4dccf330fcc7433e84d39b43e65d6b5cc6248dc2f77543.json"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/invitationResolutionOneOf.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/invitationResolutionOneOfOneone.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "crates/calendar_events/src/domain/invitations.rs"
  - "crates/calendar_events/src/outbound/pg/invitations.rs"
  - "crates/calendar_events/src/outbound/pg/test/invitations.rs"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "packages/sdk/specs/email.json"
severity: user-facing
source: backfilled
---

# fix(calendar): resolve email invitations for linked inboxes

[#8055](https://github.com/macro-inc/macro/pull/8055), merged 2026-10-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Email invitation cards incorrectly ask users to connect a calendar when their calendar belongs to a linked inbox. The calendar view already honors inbox delegation, but the invitation resolver only accepted direct ownership.

Honor the same exact-inbox `macro_user_links` grant in availability, candidate lookup, and event hydration. Regression tests cover the responding identity, another inbox under the same owner, revoked grants, and disabled/reauth/syncing states. Regenerated API/client descriptions document delegated access; no API shape changes.

Task: https://macro.com/app/task/01a13b63-ac2d-7afd-82ce-ab3f52b11b10

Validation:
- Calendar PostgreSQL suite, with `SQLX_OFFLINE` unset.
- Workspace SQLx cache generation including test queries.
- `just check` passed for the Rust change. After regenerating comments, rustfmt, Biome, and code rules pass; oxlint passes with `--no-ignore` (the wrapper otherwise errors because all changed TypeScript files are generated and ignored).
- Existing invitation UI tests and a Chromium smoke test of the real card and wire-data mapper with synthetic linked-inbox data. Verified response address, Yes/Maybe/No controls, action callback, and loss of controls when disconnected; no Google RSVP was sent.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
