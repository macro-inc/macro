# Authentication Service Configuration

## Development signup allowlist

The authentication service gates new signups with a startup-built `SignupPolicy`.
The policy is enforced authoritatively by the existing FusionAuth `user.create`
webhook at `/webhooks/user`. FusionAuth is configured for `user.create` with
`AbsoluteMajority`, so a non-2xx response from this service rejects the
transaction and aborts FusionAuth user creation.

The precheck in passwordless signup (`/login/passwordless`) exists only for a
faster user-facing `403` response. It is advisory. The transactional webhook
is the enforcement boundary for all signup paths, including SSO and future
FusionAuth-created users.

### Settings

- Doppler project: `authentication-service`
- Develop Doppler config: `dev`
- Production Doppler config: `prd`

| Setting | Format | Default |
| --- | --- | --- |
| `DEVELOPMENT_SIGNUP_ALLOWLIST_JSON` | JSON array of exact email-address strings | No default |
| `DEVELOPMENT_BYPASS_SIGNUP_ALLOWLIST` | Exactly `true` or `false` | `false` when absent |

Synthetic allowlist example only:

```json
["allowed.user@example.com", "second.user@example.net"]
```

Do not commit or paste operational allowlist values into source, docs, logs, PRs,
or generated files.

### Environment behavior

| Runtime environment | Doppler slug | Bypass | Effective signup policy |
| --- | --- | --- | --- |
| `Environment::Develop` | `dev` | Off | Allows `@macro.com` addresses and the addresses in `DEVELOPMENT_SIGNUP_ALLOWLIST_JSON`, which must be present, nonblank, valid, and non-empty. Denies every other signup. |
| `Environment::Develop` | `dev` | On | Allows all public signups. The allowlist setting is ignored even if missing or malformed. |
| `Environment::Production` | `prd` | No effect | Allows all public signups. The allowlist setting is ignored even if present or malformed. |
| `Environment::Local` | `lcl` | No effect | Allows all public signups. The allowlist setting is ignored even if present or malformed. |

With the bypass off, Develop startup fails if the allowlist setting is missing,
blank, malformed JSON, not a JSON array, empty, contains a non-string entry,
contains a blank entry, or contains an invalid email address. With the bypass
on, Develop neither requires nor parses the allowlist setting, so the bypass
takes precedence over any allowlist value. Production and Local do not require
the allowlist setting and do not parse it.

The bypass accepts only the exact values `true` and `false`. Values such as
`True`, `1`, `yes`, or an empty string fail startup in every environment,
including Production and Local, where the bypass otherwise has no effect.

### Matching and validation semantics

With the bypass off, the service parses the allowlist once at startup and
stores it in memory. Request handlers perform hash lookups only.

Normalization rules:

- Trim leading and trailing whitespace from each configured entry.
- Validate each entry with the service email parser.
- Lowercase the address after validation.
- Deduplicate normalized addresses.

Matching rules:

- Matching is exact after normalization.
- Case differences do not matter.
- `+` aliases remain distinct addresses.
- Every `@macro.com` address is allowed without being listed; subdomains and
  look-alike domains are not.
- Domains, wildcards, suffixes, patterns, and regular expressions are not
  supported in the allowlist.
- Denial responses and policy errors must not disclose configured addresses.

## GTM invite links

Macro staff (any `@macro.com` account) mint personal, 48-hour signup links from
`/app/internal/invite-links`. The recipient opens `/app/invite?token=…`, signs up,
and the account is attributed to the staff member who created the link. At the
plan step of onboarding the account sees a free-month offer instead of the plan
picker, and checkout applies a Stripe promotion code server-side. The Stripe
subscription webhook then marks the link converted.

Both settings are optional plain Doppler values (project
`authentication-service`); the service falls back to the defaults when unset.

| Setting | Default | Meaning |
| --- | --- | --- |
| `GTM_INVITE_PROMO_CODE` | `1MF` | Customer-facing Stripe promotion code applied at checkout. Must exist and be active in Stripe (`1MF` is 100% off the first month). |
| `GTM_INVITE_LINK_TTL_HOURS` | `48` | How long a link can be opened and redeemed after creation. |

Links live in the `gtm_invite_link` MacroDB table (crate `gtm_invite`); the
dashboard reads it through `GET /gtm-invite/links`.

## Shared mailboxes

Internal shared-mailbox grant relocation creates ordinary FusionAuth users for
mailbox grants. In Develop with the bypass off, those mailbox addresses must be
listed explicitly in `DEVELOPMENT_SIGNUP_ALLOWLIST_JSON` before relocation
creates the FusionAuth user. With the bypass on, Develop allows those addresses
like any other signup. Shared mailboxes get no metadata-based exemption from the
signup policy.

## Rollout

1. Configure `DEVELOPMENT_SIGNUP_ALLOWLIST_JSON` in Doppler project
   `authentication-service`, config `dev`, using only the approved operational
   addresses for the deployment. Keep values out of source control and chat.
2. Validate the Doppler configs and semantic policy resolution. The validator
   reads configs `dev` and `prd` with the Doppler token in the `DOPPLER_TOKEN`
   environment variable:

   ```bash
   nix develop --command cargo run -p authentication_service --bin authentication_service_doppler_config
   ```

3. Deploy the authentication service build that contains the signup policy.
4. Restart or replace all Develop authentication service tasks. The service
   reads both settings once at startup. Changing Doppler after deployment does
   not update running tasks.
5. Confirm Develop signups for allowed synthetic/test accounts succeed and
   unlisted synthetic/test accounts receive a generic `403` without onboarding
   side effects.

Production and Local remain allow-all and can deploy independently of the
Develop allowlist value.

### Change the bypass

To allow every public signup in Develop:

1. Set `DEVELOPMENT_BYPASS_SIGNUP_ALLOWLIST` to `true` in Doppler project
   `authentication-service`, config `dev`.
2. Restart or replace all Develop authentication service tasks.
3. Confirm that an unlisted synthetic test account can sign up.

To enforce the allowlist again:

1. Confirm that `DEVELOPMENT_SIGNUP_ALLOWLIST_JSON` lists every non-Macro
   address that still needs to sign up in Develop, including shared mailboxes.
2. Set `DEVELOPMENT_BYPASS_SIGNUP_ALLOWLIST` to `false` in config `dev`, or
   delete it.
3. Run the Doppler config validator from rollout step 2.
4. Restart or replace all Develop authentication service tasks. If the
   allowlist is missing or invalid, Develop startup fails until you fix it.
5. Confirm that an unlisted synthetic test account receives a generic `403`.

The validator skips `DEVELOPMENT_SIGNUP_ALLOWLIST_JSON` while the bypass is on.
The allowlist can become invalid without detection, so validate it before you
turn the bypass off. Accounts created while the bypass is on remain afterward.

## Rollback

- If Develop startup fails because of the allowlist, fix the Doppler JSON value
  and restart the service tasks. The service will not accept traffic until the
  Develop value is valid. Turning the bypass on also lets Develop start, but
  Develop then allows every public signup until you turn the bypass off.
- If startup fails because of `DEVELOPMENT_BYPASS_SIGNUP_ALLOWLIST`, set it to
  exactly `true` or `false`, or delete it. Then restart or replace the service
  tasks. This failure can happen in any environment.
- If a legitimate Develop signup is denied, add the address to the Doppler JSON
  array and restart or replace the authentication service tasks.
- If Develop must stop allowing every public signup, follow
  [Change the bypass](#change-the-bypass) to enforce the allowlist again.
- If the release must be reverted, roll Develop back to the previous
  authentication service deployment or task definition. Builds from before the
  bypass ignore `DEVELOPMENT_BYPASS_SIGNUP_ALLOWLIST` and enforce the allowlist,
  so keep a valid Develop allowlist configured even while the bypass is on.

## Focused verification

Useful checks after editing signup configuration behavior:

```bash
nix develop --command just rust-test -p authentication_service --lib config::test  # needs a live DATABASE_URL
nix develop --command just rust-check -p authentication_service --bin authentication_service_doppler_config
just format --check
```

Review this README and related logs before rollout to confirm they contain only
placeholders or reserved synthetic examples, never operational email addresses
or copied Doppler values.

## Team join notification rollout

`TEAM_JOIN_NOTIFICATION_DELIVERY` is an authentication-service Doppler boolean
that defaults to false. Leave it off during the reader rollout. Upgraded
authentication instances continue recording admissions while the relay is off.

1. Apply the additive database migrations. Roll out authentication service with
   the relay off. Deploy notification service and all
   GraphQL readers, including document storage service, with support for
   `team_member_joined`.
2. Release the web client after the GraphQL roll completes. The new notification
   fragment requires the upgraded schema.
3. Set `TEAM_JOIN_NOTIFICATION_DELIVERY=true` in the authentication-service
   config for that environment and restart the service through the normal
   rollout. The relay sends the queued admissions to current owners and admins.

To roll back, disable the relay first. Roll back the web client before restoring
an older GraphQL schema. Keep read support for the new notification kind while
its queue messages and stored notifications still exist. Database migrations
remain applied throughout the rollback.
