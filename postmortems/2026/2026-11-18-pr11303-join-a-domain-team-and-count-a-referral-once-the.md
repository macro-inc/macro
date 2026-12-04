---
pr: 11303
title: "fix(auth): join a domain team and count a referral once the email code is used"
date: 2026-11-18
area: "auth"
crates:
  - "authentication_service"
  - "fusionauth"
  - "integration_tests"
  - "local_e2e"
  - "local_e2e_test_support"
paths:
  - ".sqlx/query-b518c93a43ecf355a81506bae4caec4432b903253e555781c29932b996932e7c.json"
  - "crates/fusionauth/src/passwordless.rs"
  - "crates/fusionauth/src/passwordless/test.rs"
  - "crates/integration_tests/local_e2e/AGENTS.md"
  - "crates/integration_tests/local_e2e/README.md"
  - "crates/integration_tests/local_e2e/tests/email_code_signup.rs"
  - "crates/local_e2e_test_support/src/services.rs"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api/login/passwordless.rs"
  - "services/authentication_service/src/api/oauth/passwordless_callback.rs"
  - "services/authentication_service/src/api/webhooks/user/create_user_webhook.rs"
  - "services/authentication_service/src/outbound.rs"
  - "services/authentication_service/src/outbound/email_code_signup.rs"
  - "services/authentication_service/src/outbound/email_code_signup/test.rs"
  - "services/authentication_service/src/service/user/email_code_signup.rs"
  - "services/authentication_service/src/service/user/email_code_signup/test.rs"
  - "services/authentication_service/src/service/user/mod.rs"
  - "tooling/xtask/crates/xtask_local/src/local/e2e.rs"
  - "tooling/xtask/crates/xtask_local/src/local/e2e/test.rs"
severity: user-facing
source: enriched
---

# fix(auth): join a domain team and count a referral once the email code is used

[#11303](https://github.com/macro-inc/macro/pull/11303), merged 2026-11-18.

## Symptom

Starting email-code signup could join a domain team and count a referral before the user used a code.

## Root cause

Signup side effects were tied to account creation, and referral and user metadata were not carried through the passwordless completion flow.

## Fix

Pass referral state through `fusionauth/src/passwordless.rs` and run domain join and referral processing on the first completed code sign-in. Expose the auth service address to local end-to-end tests.

## How it was found

_not recorded_

## Prevention

Update passwordless state tests and add signup completion coverage in `services/authentication_service/src/service/user/email_code_signup/test.rs` and the local end-to-end setup.

## Prior art

None found.
