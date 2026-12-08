# authentication_service

Sign-in and identity: FusionAuth login, sessions and JWTs, signup policy, OAuth
linking, Stripe checkout, API keys, account merge and deletion; also hosts the
`team_agents` and computers routers. `SignupPolicy` is enforced by the
FusionAuth `user.create` webhook, not the precheck routes. Docs:
[Stripe event inbox](../../docs/architecture/stripe-event-inbox.md),
[computer Stripe items](../../docs/runbooks/computer-stripe-items.md).

## Checks

- `cargo test -p authentication_service`; `--lib config::test` needs a live
  `DATABASE_URL`. Validate Doppler with the `authentication_service_doppler_config` bin.

## Gotchas

- Email sign-in, `/user/agent_setup`, `/link/gmail`, `/link/github` and
  `/jwt/macro_api_token` refuse programs (403), as new credential routes must;
  minting, linking, merge, delete use `AccountHolderOrInternal`. Never gate on
  `isAgent`; `/internal/artifact_credential` signs only artifact scopes.
- `POST /login/passwordless` creates the account before any code is used: grant
  nothing (domain team, referral) until the first redeem
  (`src/service/user/email_code_signup.rs`).
- Signup denials never disclose allowlist addresses.
- Third-party failures answer 502/503 (`UpstreamErrorResponse`), not 500;
  refused grants stay 403 (`/internal/google_access_token`) and 401
  (`/internal/microsoft_access_token`). A refused Microsoft refresh is
  recorded, never revoked. FusionAuth `UserDoesNotExist` means "not linked".
- Microsoft refresh tokens keep their pre-`macro_kms` KMS context and associated
  data (`microsoft_token_cipher.rs`, pinned by its `test.rs`); never change either.
- Never rotate a Stripe checkout idempotency key after an ambiguous failure: it
  can double-bill. `POST /webhooks/user/stripe` only verifies and stores;
  consumers are pure (`src/domain/stripe_consumers.rs`).
- Computers are free: nothing here bills one. Set `COMPUTERS_AGENT_EFFECTS=true`
  wherever the rollout is on, or agent effects wait in the outbox.
- New Outlook connections need `OUTLOOK_CONNECTIONS_ENABLED` and the user's
  `enable-outlook` flag; reconnects read neither.
- Session codes redeem once; never record the code, a `token=` URL or a refresh
  token. User ids are emails: spans record counts.
- `POST /logout` works with an expired token and checks `Origin`; a 200 doesn't
  confirm FusionAuth sessions ended.
- `/oauth/redirect` `invalid_origin`: the page is missing from
  `infra/stacks/fusionauth-instance/origins.ts`.
- Microsoft sign-in requires a verified ID-token email matching UserInfo when
  supplied. Organizational accounts need positive `xms_edov`; only the exact
  signed consumer tenant and issuer may omit it. Explicit negative or malformed
  claims still fail. Keep the provider's issuer discovery and verification setting.
- Some older `"User"` ids keep capitals; only the profile delete matches them
  case-insensitively.
- Deploy server endpoints before callers. Serve gRPC beside REST during rollout.
