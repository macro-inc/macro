---
pr: 686
title: "fix(email): finish an inbox connect only in the browser that consented"
date: 2026-12-10
area: "email"
crates:
  - "authentication_service"
  - "email_core"
  - "email_e2e"
  - "email_service"
  - "macro_db_client"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/auth/EmailAuth.test.tsx"
  - "apps/web/src/features/auth/EmailAuth.tsx"
  - "apps/web/src/features/auth/tests/inbox-link-deep-link.test.tsx"
  - "apps/web/src/lib/core/email-link/index.ts"
  - "apps/web/src/lib/service-clients/service-email/client.test.ts"
  - "apps/web/src/lib/service-clients/service-email/client.ts"
  - "apps/web/src/lib/service-clients/service-email/generated/schemas/initUserParams.ts"
  - "apps/web/src/lib/service-clients/service-email/openapi.json"
  - "apps/web/tests/email-e2e/harness/linking.ts"
  - "apps/web/tests/email-e2e/harness/local-stack.ts"
  - "apps/web/tests/email-e2e/harness/sign-in.ts"
  - "apps/web/tests/email-e2e/harness/states-settings.ts"
  - "apps/web/tests/email-e2e/harness/ways-home.ts"
  - "apps/web/tests/email-e2e/harness/ways-settings-more.ts"
  - "crates/email/email/core/AGENTS.md"
  - "crates/email/email/core/src/inbox_link_completion.rs"
  - "crates/email/email/core/src/inbox_link_completion/test.rs"
  - "crates/email/email/core/src/lib.rs"
  - "crates/email/email/core/src/mailbox/connection.rs"
  - "crates/email/email/core/src/mailbox/connection/gmail.rs"
  - "crates/email/email/core/src/mailbox/connection/models.rs"
  - "crates/email/email/core/src/mailbox/connection/test.rs"
  - "crates/email/email/core/src/mailbox/connection/test/fixtures.rs"
  - "crates/email/email/core/src/mailbox/initialization.rs"
  - "crates/email/email/core/src/mailbox/initialization/test.rs"
  - "crates/macro_db/macro_db_client/migrations/20261210141611_in_progress_user_link_completion_digest.sql"
  - "crates/macro_db/macro_db_client/src/in_progress_user_link.rs"
  - "crates/macro_db/macro_db_client/src/in_progress_user_link/test.rs"
  - "crates/testing/email_e2e/AGENTS.md"
  - "crates/testing/email_e2e/src/lib.rs"
  - "crates/testing/email_e2e/src/sign_in.rs"
  - "crates/testing/email_e2e/src/user.rs"
  - "crates/testing/email_e2e/tests/maintenance.rs"
  - "crates/testing/email_e2e/tests/state_delegation.rs"
  - "crates/testing/email_e2e/tests/sync_backfill.rs"
  - "crates/testing/email_e2e/tests/sync_linking.rs"
  - "docs/agent-guide/login.md"
  - "packages/sdk/generated/email/types.gen.ts"
  - "packages/sdk/specs/email.json"
  - "postmortems/2026/2026-12-10-pr686-finish-an-inbox-connect-only-in-the-browser-that-consented.md"
  - "services/authentication_service/src/api/oauth2/account_link.rs"
  - "services/authentication_service/src/api/oauth2/account_link/test.rs"
  - "services/authentication_service/src/api/oauth2/google.rs"
  - "services/authentication_service/src/api/oauth2/microsoft.rs"
  - "services/authentication_service/src/domain/microsoft.rs"
  - "services/authentication_service/src/domain/microsoft/test.rs"
  - "services/authentication_service/src/outbound/google_identity_links/test.rs"
  - "services/authentication_service/src/outbound/microsoft/repository.rs"
  - "services/authentication_service/src/outbound/microsoft/repository/test.rs"
  - "services/authentication_service/src/rpc/fakes.rs"
  - "services/email_service/src/api/email/init.rs"
  - "services/email_service/src/api/email/init/test.rs"
  - "services/email_service/src/outbound/inbox_connection/links.rs"
  - "services/email_service/src/outbound/mailbox_init.rs"
  - "services/email_service/src/outbound/mailbox_init/test.rs"
severity: user-facing
source: written
---

# fix(email): finish an inbox connect only in the browser that consented

[#686](https://github.com/macro-inc/macro-internal/pull/686).

## Symptom

An account that started a Gmail or Outlook connect and got someone else to
approve its consent screen could finish the connect and receive that person's
mailbox, including one already connected to another account.

## Root cause

`/email/init` checked only that the caller owned the link attempt. The
attempt's owner is the account that started the flow, while the mailbox
recorded on it is whichever one approved the consent screen; nothing tied the
two together. The signed link state (prior art below) proved the callback came
from a flow Macro started, not that the same browser finished it.

## Fix

The provider callback mints a random completion token, stores only its SHA-256
digest on the attempt (`in_progress_user_link.completion_digest`, written with
the consented mailbox), and returns the token only to the browser that
consented, in the callback redirect's `token` parameter. `/email/init` finishes
an attempt only with a matching `completion_token`: Gmail checks it with the
attempt it reads, Outlook before it fetches the grant. A mismatch discards a
Gmail attempt and refuses an Outlook one. The web, desktop and mobile callbacks
forward the token.

## How it was found

Code reading during a security review of the connect flow.

## Prevention

`inbox_link_completion/test.rs` covers the token and digest.
`an_owner_without_the_consenting_browsers_token_gets_no_mailbox` (Gmail) and
`an_owner_without_the_consenting_browsers_token_adopts_nothing` (Outlook) fail
with the check removed; `only_the_consenting_browsers_token_finishes_an_outlook_attempt`
covers the stored digest against Postgres. The auth service tests check the
callback stores the digest and returns the token, and the e2e harnesses finish
sign-ins only through the token.

## Prior art

- #7720 (`2026-10-07-pr7720-sign-link-state.md`) signed and expired the link
  state; any browser holding the consent URL could still complete it.
- #11412 and #3771 changed the init adoption path for other reasons and kept
  the owner-only check.
