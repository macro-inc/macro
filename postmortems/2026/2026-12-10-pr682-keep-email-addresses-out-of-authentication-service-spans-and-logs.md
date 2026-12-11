---
pr: 682
title: "fix(auth): keep email addresses out of authentication service spans and logs"
date: 2026-12-10
area: "auth"
crates:
  - "authentication_service"
paths:
  - ".agents/rules/observability.md"
  - "postmortems/2026/2026-12-10-pr682-keep-email-addresses-out-of-authentication-service-spans-and-logs.md"
  - "rules/ast-grep/rust-auth-span-no-email.yml"
  - "rules/ast-grep-tests/rust-auth-span-no-email-test.yml"
  - "rules/ast-grep-tests/__snapshots__/rust-auth-span-no-email-snapshot.yml"
  - "services/authentication_service/src/api/cursor_api_key/delete_cursor_api_key.rs"
  - "services/authentication_service/src/api/cursor_api_key/get_cursor_api_key.rs"
  - "services/authentication_service/src/api/cursor_api_key/list_cursor_models.rs"
  - "services/authentication_service/src/api/cursor_api_key/put_cursor_api_key.rs"
  - "services/authentication_service/src/api/cursor_api_key/put_cursor_default_model.rs"
  - "services/authentication_service/src/api/email/generate_email_link.rs"
  - "services/authentication_service/src/api/email/resend_fusionauth_verify_user_email.rs"
  - "services/authentication_service/src/api/github_pull_requests.rs"
  - "services/authentication_service/src/api/internal/post_get_existing_users.rs"
  - "services/authentication_service/src/api/link/create_in_progress_link.rs"
  - "services/authentication_service/src/api/link/github.rs"
  - "services/authentication_service/src/api/link/gmail.rs"
  - "services/authentication_service/src/api/link/outlook.rs"
  - "services/authentication_service/src/api/login/apple.rs"
  - "services/authentication_service/src/api/login/passwordless.rs"
  - "services/authentication_service/src/api/login/password.rs"
  - "services/authentication_service/src/api/merge/create_merge_request.rs"
  - "services/authentication_service/src/api/middleware/rate_limit/passwordless.rs"
  - "services/authentication_service/src/api/mobile_welcome_email.rs"
  - "services/authentication_service/src/api/oauth2/github.rs"
  - "services/authentication_service/src/api/oauth/oauth_redirect.rs"
  - "services/authentication_service/src/api/permissions_extractor.rs"
  - "services/authentication_service/src/api/permissions/get_user_permissions.rs"
  - "services/authentication_service/src/api/user/agent_setup.rs"
  - "services/authentication_service/src/api/user/delete_user.rs"
  - "services/authentication_service/src/api/user/get_legacy_user_permissions.rs"
  - "services/authentication_service/src/api/user/get_name.rs"
  - "services/authentication_service/src/api/user/get_user_info.rs"
  - "services/authentication_service/src/api/user/get_user_link_exists.rs"
  - "services/authentication_service/src/api/user/get_user_organization.rs"
  - "services/authentication_service/src/api/user/get_user_quota.rs"
  - "services/authentication_service/src/api/user/patch_ai_consent.rs"
  - "services/authentication_service/src/api/user/patch_tutorial.rs"
  - "services/authentication_service/src/api/user/patch_user_group.rs"
  - "services/authentication_service/src/api/user/patch_user_onboarding.rs"
  - "services/authentication_service/src/api/user/post_get_names.rs"
  - "services/authentication_service/src/api/user/post_profile_pictures.rs"
  - "services/authentication_service/src/api/user/profile_picture_change.rs"
  - "services/authentication_service/src/api/user/put_name.rs"
  - "services/authentication_service/src/api/user/put_profile_picture_file.rs"
  - "services/authentication_service/src/api/user/put_profile_picture.rs"
  - "services/authentication_service/src/api/user/stripe/create_portal_session.rs"
  - "services/authentication_service/src/api/webhooks/user/create_user_webhook.rs"
  - "services/authentication_service/src/api/webhooks/user/delete_user_webhook.rs"
  - "services/authentication_service/src/api/webhooks/user/populate_jwt.rs"
  - "services/authentication_service/src/api/webhooks/user/update_name.rs"
  - "services/authentication_service/src/outbound/user_deletion.rs"
  - "services/authentication_service/src/service/user/create_user.rs"
  - "services/authentication_service/src/service/user/delete_user.rs"
severity: internal
source: written
---

# fix(auth): keep email addresses out of authentication service spans and logs

[#682](https://github.com/macro-inc/macro-internal/pull/682).

## Symptom

Authentication service spans and log events carried email addresses: the request email on login, passwordless, resend, merge and webhook spans, the passwordless rate-limit events, and the email-form Macro user id on most user handler spans.

## Root cause

Handlers named `email = %req.email` or `user_id = %...macro_user_id` in `#[tracing::instrument]` fields and event macros, and a `MacroUserId` is `macro|<address>`. Some instrument attributes skipped too little and recorded whole requests, names, OAuth codes or id tokens by `Debug`.

## Fix

Drop those fields, record the FusionAuth user id (opaque) where the handler holds it, skip the arguments that carried personal data or credentials, and record counts in place of id lists.

## How it was found

Code reading of the authentication service's instrument attributes against the observability rule.

## Prevention

The ast-grep rule `rust-auth-span-no-email` fails the scan when an authentication service span or event records an email field, a `.email` value, or an email-form user id. It finds 55 hits on the base and none after the fix.

## Prior art

- [#11712](https://github.com/macro-inc/macro/pull/11712): kept emails out of contacts spans.
- [#11784](https://github.com/macro-inc/macro/pull/11784): recorded the opaque user id on import spans in place of the email; the same replacement is used here.
- [#12727](https://github.com/macro-inc/macro/pull/12727): kept email-form user ids off search traces, with span-field tests.
