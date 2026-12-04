---
pr: 11902
title: "fix(auth): delete profiles whose stored id has capitals"
date: 2026-11-23
area: "auth"
crates:
  - "authentication_service"
  - "macro_db_client"
paths:
  - ".sqlx/query-9dbe4b192519e7c736a47bd39b923e20d91946ef943fb9843527233b340fd229.json"
  - "crates/macro_db_client/src/user/delete_user.rs"
  - "crates/macro_db_client/src/user/delete_user/test.rs"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/service/user/delete_user.rs"
  - "services/authentication_service/src/service/user/delete_user/test.rs"
severity: user-facing
source: backfilled
---

# fix(auth): delete profiles whose stored id has capitals

[#11902](https://github.com/macro-inc/macro/pull/11902), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

Some older accounts have a `"User"` id stored with capitals
(`macro|Name@Example.com`). The delete-user webhook lowercases profile ids
(`MacroUserIdStr`), so the profile delete,
`DELETE FROM "User" WHERE id = $1 AND macro_user_id = $2`, matched nothing and
returned `RowNotFound`. `delete_user_data` stopped there: teams, items,
onboarding, scheduled actions and agent sessions were already cleaned up, but
the profile row, billing customer and `macro_user` row were never deleted, and
the sign-in provider does not redeliver the webhook.

Task: https://macro.com/app/task/01a2094a-308f-786c-82b8-70784dcecedd

## Fix

- `macro_db_client::user::delete_user` matches the account's profiles
  case-insensitively: `WHERE macro_user_id = $2 AND lower(id) = lower($1)`.
  The account scope stays, and it bounds the rows compared to that account's
  few profiles.
- `delete_user_data` runs each canonical profile id once. Two stored
  profiles that differ only in case share one canonical id, and the
  case-insensitive delete removes both rows, so a second pass would fail
  with `RowNotFound` before the billing and account steps.
- DB tests: a profile stored with capitals is deleted by its canonical id
  (fails with `RowNotFound` before this change), and a profile of another
  account is not.
- `services/authentication_service/AGENTS.md` notes which deletion steps
  match legacy-cased ids.

The other steps were checked. Scheduled actions, agent sessions, onboarding
and contacts store the canonical id on both sides, and billing and the
account are keyed by account id. Team removal (`team_user.user_id`, which has
a foreign key to `"User".id`) and DSS item deletion (`"Document".owner`,
`"Chat"."userId"`, `"Project"."userId"`) still match the id exactly; see
Follow-ups.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
