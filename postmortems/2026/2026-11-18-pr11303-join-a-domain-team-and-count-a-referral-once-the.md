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
source: backfilled
---

# fix(auth): join a domain team and count a referral once the email code is used

[#11303](https://github.com/macro-inc/macro/pull/11303), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

An account created by an email-code request now joins its email domain's team and counts toward a referral when the first code is used, instead of at creation. Email-code login carries the referral code and user data through to that point. Adds a local end-to-end test and gives local e2e tests the authentication service's address.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/integration_tests/local_e2e/tests/email_code_signup.rs`

## Prior art

_not recorded_
