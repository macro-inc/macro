# authentication_service

Sign-in and identity: FusionAuth login, sessions and JWTs, signup policy, OAuth
linking, Stripe checkout, API keys, account merge and deletion; also hosts the
`team_agents` and computers routers. `SignupPolicy` is enforced by the
FusionAuth `user.create` webhook, not the precheck routes. Docs:
[Stripe event inbox](../../docs/architecture/stripe-event-inbox.md),
[computer Stripe items](../../docs/runbooks/computer-stripe-items.md).

## Checks

- `just rust-test -p authentication_service`; `--lib config::test` needs a live
  `DATABASE_URL`. Check Doppler with the `authentication_service_doppler_config` bin.

## Gotchas

- Email sign-in, `/user/agent_setup`, `/link/gmail`, `/link/github` and
  `/jwt/macro_api_token` refuse programs (403), as new credential routes must;
  minting, linking, merge, delete use `AccountHolderOrInternal`. Never gate on
  `isAgent`; `/internal/artifact_credential` signs only artifact scopes.
- `POST /login/passwordless` makes the account before a code is used, under
  a global ceiling (`email_code_signup_ceiling.rs`): grant nothing (domain team,
  referral) until the first redeem (`email_code_signup.rs`).
- Signup denials never disclose allowlist addresses.
- Third-party failures answer 502/503 (`UpstreamErrorResponse`), not 500;
  internal gRPC (`authentication_service_rpc`, port 8445, unconditional
  `INTERNAL_RPC_*` mTLS) maps refused Google grants to `Forbidden` and Microsoft
  grants to `ReauthorizationRequired`. A refused Microsoft refresh is recorded,
  never revoked; FusionAuth `UserDoesNotExist` means "not linked".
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
- Microsoft sign-in needs a verified ID-token email matching UserInfo when
  present. Org accounts need positive `xms_edov`; only the exact signed consumer
  tenant/issuer may omit it. Negative/malformed claims fail. Keep issuer discovery.
- Some older `"User"` ids keep capitals; only profile delete matches
  case-insensitively. Deploy server endpoints before web clients that need them.
