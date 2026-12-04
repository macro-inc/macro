# authentication_service

## What it is

Account sign-in and identity: FusionAuth-backed login, session and JWT issuance,
signup policy, OAuth account linking (Google, Microsoft, GitHub), Stripe
checkout and subscription status, API keys, and account merge and deletion. It
also hosts the `team_agents` and Macro computers routers.

## Start here

- `src/api.rs`: route modules and the router; `src/openapi.rs` documents them.
- `src/api/middleware/mod.rs`: the program and bot refusals on sensitive routes.
- `src/service/signup_policy/`: `SignupPolicy`, enforced by the FusionAuth
  `user.create` webhook (`src/api/webhooks`), not the public precheck routes.
- `src/service/subscription_checkout.rs`: trial eligibility and checkout terms.
- `src/config.rs`, `src/doppler_config.rs`: config and the Doppler validator bin.
- `README.md`: the Develop signup allowlist and GTM invite links.

## Scope

- Not here: authorization on other entities → `crates/macro_authorization`;
  AI credits → `crates/ai_billing`; team lifecycle and seats → `crates/teams`;
  interface language → `crates/user_language`; agent teammates →
  `crates/team_agents`; Stripe event storage → `crates/stripe_inbox`.

## Recipes

- Add a route: domain crate (if any) → `src/api/<area>.rs` → `src/api.rs` →
  `src/openapi.rs`.
- Add a config value: `src/config.rs` → Doppler project `authentication-service`
  → verify with the `authentication_service_doppler_config` bin.

## Checks

- `cargo test -p authentication_service` (`SQLX_OFFLINE` unset).
- Signup policy: `cargo test -p authentication_service --lib config::test` (needs
  a live `DATABASE_URL`) and
  `cargo run -p authentication_service --bin authentication_service_doppler_config`.

## Gotchas

- Email sign-in, `/user/agent_setup`, `/link/gmail`, `/link/github` and
  `/jwt/macro_api_token` refuse an agent's program (403): each would hand a
  program a lasting credential or sign-in. Keep new credential routes behind the
  same refusals, and use `AccountHolderOrInternal` for routes that mint
  credentials, link a sign-in, merge or delete the account.
- Agents can do everything a person can; don't gate general actions on
  `isAgent`, which only changes signup and labeling.
- `POST /login/passwordless` creates the account before any code is used. Grant
  nothing (domain team, referral) until the first code is redeemed
  (`src/service/user/email_code_signup.rs`).
- Signup denials never disclose allowlist addresses; never paste operational
  addresses into code, logs or docs.
- Answer third-party failures 502/503 (`UpstreamErrorResponse`), not 500.
  `/internal/google_access_token` stays 403 for grants Google refuses and
  `/internal/microsoft_access_token` 401: a 500 makes callers retry. A refused
  Microsoft refresh is recorded, never revoked.
- FusionAuth's `UserDoesNotExist` for a link owner means "not linked", not 500.
- Never rotate a Stripe checkout idempotency key after an ambiguous failure: it
  can double-bill (`billing.checkout` spans hold the reconciliation fields).
- `POST /webhooks/user/stripe` only verifies and stores the event; consumers
  decide in pure functions (`src/domain/stripe_consumers.rs`).
- Computers are free: nothing here bills a computer. Set
  `COMPUTERS_AGENT_EFFECTS=true` wherever the computers rollout is on, or agent
  effects wait in the outbox.
- New Outlook connections need `OUTLOOK_CONNECTIONS_ENABLED` and the user's
  `enable-outlook` flag (`src/domain/microsoft.rs`); reconnects read neither.
- Session codes redeem once; never record the code, a `token=` URL or a refresh
  token in spans, logs or `Debug`. Macro user ids are emails: spans record counts.
- `POST /logout` works with an expired token and checks `Origin`; a 200 does not
  confirm FusionAuth sessions ended.
- `/oauth/redirect` `invalid_origin` means the page is missing from
  `infra/stacks/fusionauth-instance/origins.ts`.
- Some older `"User"` ids keep capitals; only the profile delete matches them
  case-insensitively.
- Deploy server endpoints (trial eligibility, GitHub grant refresh) before the
  web clients that need them.

## Related

- Docs: `docs/architecture/stripe-event-inbox.md` ·
  `docs/runbooks/stripe-event-inbox.md` · `docs/runbooks/computer-stripe-items.md`
- Rules: `.agents/rules/config-and-service-urls.md` · `.agents/rules/rust/security.md`
