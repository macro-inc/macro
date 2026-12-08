---
pr: 14896
title: "fix(auth): recover stranded sign-ups after timeout or failed deletion"
date: 2026-12-08
area: "auth"
crates:
  - "macro_db_client"
  - "authentication_service"
  - "fusionauth-instance"
  - "xtask_local"
paths:
  - "crates/macro_db/macro_db_client/migrations/20261208183511_add_macro_user_signup_confirmed.sql"
  - "crates/macro_db/macro_db_client/migrations/20261208191053_index_in_progress_email_link_macro_user_id.sql"
  - "crates/macro_db/macro_db_client/src/macro_user.rs"
  - "crates/macro_db/macro_db_client/src/user/create_user.rs"
  - "crates/macro_db/macro_db_client/src/user/get.rs"
  - "crates/macro_db/macro_db_client/src/user/mod.rs"
  - "crates/macro_db/macro_db_client/src/user/signup_recovery.rs"
  - "crates/macro_db/macro_db_client/src/user/signup_recovery/test.rs"
  - "infra/stacks/fusionauth-instance/README.md"
  - "infra/stacks/fusionauth-instance/index.ts"
  - "infra/stacks/fusionauth-instance/update-theme-message.ts"
  - "services/authentication_service/src/api/webhooks/user/create_user_webhook.rs"
  - "services/authentication_service/src/api/webhooks/user/create_user_webhook/test.rs"
  - "services/authentication_service/src/api/webhooks/user/delete_user_webhook.rs"
  - "services/authentication_service/src/api/webhooks/user/populate_jwt.rs"
  - "services/authentication_service/src/api/webhooks/user/populate_jwt/test.rs"
  - "services/authentication_service/src/outbound.rs"
  - "services/authentication_service/src/outbound/signup_recovery.rs"
  - "services/authentication_service/src/service/user/create_user.rs"
  - "services/authentication_service/src/service/user/mod.rs"
  - "services/authentication_service/src/service/user/signup_recovery.rs"
  - "services/authentication_service/src/service/user/signup_recovery/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/kickstart.rs"
  - "tooling/xtask/crates/xtask_local/src/local/kickstart/test.rs"
severity: user-facing
source: written
---

# fix(auth): recover stranded sign-ups after timeout or failed deletion

[#14896](https://github.com/macro-inc/macro/pull/14896).

## Symptom

A person whose first sign-up attempt timed out (or whose prior account deletion failed halfway) was permanently blocked from signing up again with the same email address, seeing a generic sign-in error worded specifically about an additional Gmail inbox even when no connected inbox was involved.

## Root cause

FusionAuth called `/webhooks/user` (`user.create`) transactionally with a 2 s read timeout (`connectTimeout: 1000, readTimeout: 2000`). When `create_user_webhook` took longer than 2 s under load and Redis errors, FusionAuth rolled back its user while the handler kept running and committed `macro_user` and `"User"` keyed by the rolled-back FusionAuth id. Every retry got a new FusionAuth id, hit an existing MacroDB account under the dead id, and bailed with `"cannot login through secondary account link"`; FusionAuth's `[IdentityProviderValidationException]` theme copy blamed an additional inbox for every unexpected failure. `user.delete.complete` shared the same 2 s timeout and non-transactional failure mode, stranding confirmed or profile-less MacroDB rows after FusionAuth hard-deleted the user.

## Fix

Added `macro_user.signup_confirmed` (`BOOLEAN NOT NULL DEFAULT TRUE`, inserted `FALSE` by `create_user`, confirmed on `user.create.complete` and fail-closed in `populate_jwt` on first login) and a concurrent index on `in_progress_email_link(macro_user_id)`. On email conflict in `create_user_webhook`, protected/non-FusionAuth/merging accounts and secondary linked emails are rejected immediately; all other conflicts query FusionAuth `GET /api/user/{existing_id}` under a single 9 s request-wide recovery deadline (3 s lookup cap, returning 502/503 via `UpstreamErrorResponse` on upstream failures). On confirmed 404, unconfirmed single-profile sign-ups with no non-cascading FusionAuth-id references are atomically re-keyed in place, while confirmed or profile-less leftovers acquire a shared semaphore-bounded Postgres advisory lock (also taken by `delete_user_webhook`) and run fail-closed `delete_user_data` within the remaining recovery deadline before onboarding fresh. Made post-commit `delete_organization_invitation` best-effort, bounded concurrent post-commit Redis writes to 250 ms, raised `create-user-webhook` (5 s / 15 s) and `delete-user-webhook` (5 s / 30 s) timeouts in Pulumi and local kickstart, and neutralized `[IdentityProviderValidationException]` copy in `update-theme-message.ts`.

## How it was found

User sign-up failure report investigated via FusionAuth event logs (`Read timed out` on `UserCreate`, `WebhookTransactionException` on retries, 404 from `/api/user/{id}`), Datadog traces (`create_user_webhook` durations of 3.4 s and 6.9 s), and `user.delete.complete` timeout/500 counts.

## Prevention

Added Postgres and wiremock integration tests covering stranded aborted sign-up adoption, confirmed/profile-less failed-deletion cleanup, rejection of active/deactivated FusionAuth users, fail-closed handling of FusionAuth outages, protection of promoted shared mailboxes and non-cascading FusionAuth-id tables, advisory-lock serialization of concurrent orphan cleanups, `populate_jwt` confirmation fallback, and `xtask_local` kickstart webhook timeout bounds.

## Prior art

- [#4514](https://github.com/macro-inc/macro/pull/4514) (`postmortems/2026/2026-07-06-pr4514-delete-account-race-can-permanently-brick-an.md`): added secondary-account-link conflict detection in `create_user_webhook.rs` and required matching `macro_user_id` in `delete_user.rs`.
- [#9299](https://github.com/macro-inc/macro/pull/9299) (`postmortems/2026/2026-11-02-pr9299-clarify-identity-provider-sign-in-failures.md`): introduced `update-theme-message.ts` wording `[IdentityProviderValidationException]` around additional Gmail inboxes.
- [#10879](https://github.com/macro-inc/macro/pull/10879) (`postmortems/2026/2026-11-16-pr10879-fill-missing-theme-keys-and-templates-when.md`): filled missing FusionAuth theme keys/templates with JSON Patch `test` guards in `update-theme-message.ts`.
- [#8411](https://github.com/macro-inc/macro/pull/8411) (`postmortems/2026/2026-10-22-pr8411-stop-answering-500-for-gmail-links-of-deleted.md`): distinguished FusionAuth `UserDoesNotExist` (404) from upstream outages when verifying deleted users.
- [#1027](https://github.com/macro-inc/macro/pull/1027) (`postmortems/2026/2026-01-15-pr1027-correct-delete-event-for-delete-webhook.md`): moved the account deletion webhook to non-transactional `user.delete.complete`.
