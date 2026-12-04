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
  `/jwt/macro_api_token` refuse an agent's program (403). Keep new credential
  routes behind the same refusals; minting, linking, merge and delete use
  `AccountHolderOrInternal`. Otherwise never gate on `isAgent`.
- `POST /login/passwordless` creates the account before any code is used: grant
  nothing (domain team, referral) until the first redeem
  (`src/service/user/email_code_signup.rs`).
- Signup denials never disclose allowlist addresses.
- Third-party failures answer 502/503 (`UpstreamErrorResponse`), not 500;
  refused grants stay 403 (`/internal/google_access_token`) and 401
  (`/internal/microsoft_access_token`). A refused Microsoft refresh is
  recorded, never revoked. FusionAuth `UserDoesNotExist` means "not linked".
- Microsoft refresh tokens are `macro_kms` envelopes (`src/microsoft_token_cipher.rs`)
  whose rows predate the standard context: `unmigrated_context` spells their exact KMS
  context and associated data, after normalizing owner and mailbox. Changing either
  strands every stored grant; its `test.rs` pins both and opens a token the old cipher
  sealed. `encryption_version` is an `integer`, converted to `SchemeVersion` in the
  repository.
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
- Some older `"User"` ids keep capitals; only the profile delete matches them
  case-insensitively.
- Deploy server endpoints before the web clients that need them.
