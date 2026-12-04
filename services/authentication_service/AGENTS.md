# authentication_service

## What it is

Account sign-in and identity feature: FusionAuth-backed login, session/JWT
issuance, signup policy and allowlisting, OAuth/OAuth2 account linking
(Google/Microsoft/GitHub), subscription checkout status, Cursor/Codex API
key issuance, and account merge/link flows.

## Start here

- `src/api.rs`: route module list (`login`, `oauth`, `oauth2`, `session`,
  `jwt`, `webhooks`, `signup_policy`, `codex`, `cursor_api_key`, `merge`, ...).
- `src/service/signup_policy/`: `SignupPolicy` built at startup; enforced
  authoritatively by the FusionAuth `user.create` webhook
  (`src/api/webhooks`), not by the public precheck routes.
- `src/config.rs` + `src/doppler_config.rs`: env vars and the Doppler config
  validator binary (`authentication_service_doppler_config`).
- `README.md`: the Develop signup allowlist (bypass flag, rollout/rollback
  steps) and GTM invite links — read before touching signup policy.

## Scope

- Owns: FusionAuth-backed login/session issuance, JWT minting, signup
  allowlisting, OAuth/OAuth2 account linking, GTM invite links, the platform
  status banner API (`crates/system_status`), shared-mailbox
  relocation signup, Cursor/Codex API key endpoints, introductory trial
  eligibility and subscription checkout, and Macro computers (free for
  teams on a paid plan; the `hosted_runtimes` team and internal routers, mounted with a
  `ComputerService` built here), and agent teammates (`crates/team_agents`
  at `/team_agents`, plus its internal enrollment and finish-removal
  routes; computer-facing
  addresses come from `team_agents::outbound::agent_addresses`).
- Not here: authorization/permission decisions on other entities →
  `crates/macro_authorization`; metered AI credits → `crates/ai_billing`;
  team lifecycle and seats → `crates/teams`; a person's interface language
  (`/user/language`) → `crates/user_language`.

The authenticated GitHub pull-request router exposes `POST /github_pull_requests/merge_options` and `POST /github_pull_requests/auto_merge`, returning the viewer's live GitHub merge options. Immediate merge still accepts `mergeMethod`, now validated against current repository settings. Native stacks require `includeStack`; merge responses distinguish pending, merged, enqueued, and failed. `POST /github_pull_requests/merge_status` reads one accepted UUID with the same linked viewer grant.

Name reads (`/user/get_names`, `/user/get_names_with_email`, `/user/name`)
carry `email`, the address to show and copy (`domain/shown_emails.rs`): a
person's is their id's; an agent teammate's is its ready mailbox address from
agent_mailbox's `MailboxAddresses`, else none. A `.invalid` placeholder is
never served; a failed mailbox read hides agents' addresses, not the names.

## Recipes

- Add a route: domain crate (if any) → `src/api/<area>.rs` → `src/api.rs`
  (router) → `src/openapi.rs`.
- Change signup policy: `src/service/signup_policy/` → `src/config.rs` → the
  Develop allowlist rollout steps in `README.md`.
- Add a config value: `src/config.rs` → Doppler project
  `authentication-service` → verify with
  `authentication_service_doppler_config`.

## Computer workers

- Set `COMPUTERS_AGENT_EFFECTS=true` wherever the computers rollout is on: it runs the computers agents worker, the only consumer of `UndoAgentInvite`. Absent means off, and those effects wait in the outbox until it is on.

## Agent browser proxy pool

- The pool's routes and round run in agent_harness_service. Operators use
  `teammates_admin proxies` (see `tooling/teammates_admin/AGENTS.md`). `AGENT_BROWSER_PROXY_KMS_KEY_ID`
  stays required here, unread, until a later change removes it after the
  harness has taken over in each environment.

## Checks

- `cargo test -p authentication_service` (`SQLX_OFFLINE` unset).
- Signup-policy changes specifically:
  `cargo test -p authentication_service --lib config::test` (the lib's
  test-only queries need a live `DATABASE_URL`) and
  `cargo run -p authentication_service --bin authentication_service_doppler_config`.

## Macro computers

Computers are free: nothing here charges, bills or reads Stripe for a
computer. Team computer purchase and offers use the shared fail-closed
`enable-macro-computers` rollout via `ComputerService::with_rollout`; compose
it from the existing PostHog provider. Existing management keeps its authorization
policy. Every computer HTTP use case also requires a fresh
host heartbeat through `PgComputerRepo` and returns typed 503 before reads or
effects when detached. The five-minute freshness policy belongs to hosted runtimes;
authentication has no fleet selector or startup availability latch.

- `src/outbound/paid_plan.rs`: `TeamPaidPlan`, the `hosted_runtimes`
  `PaidPlan` port: a purchase needs a team subscription that is not
  trialing (`teams`' `TeamSubscriptionTerms`). A trial is 403
  `team_on_trial`; no subscription is 422.
- The reservation confirm worker (`run_computer_reservation_confirm`:
  converts reservations a purchase request didn't) and taking back the agent
  teammates of computers released after a failed first start
  (`run_computer_agent_effects`, with the team_agents service as
  `AgentInvites`) run on their own `TaskTracker` (`computer_workers`),
  drained at shutdown.
- Team deletion releases the team's computers first through
  `TeamOwnedEntityCleanupAdapter::release_computers`, backed by
  `hosted_runtimes`' `TeamComputerRelease` (needs only the repository).
- Computers billed before they were free keep their Stripe items until an
  operator removes them: see
  [docs/runbooks/computer-stripe-items.md](../../docs/runbooks/computer-stripe-items.md).

## Stripe webhook and inbox

- `POST /webhooks/user/stripe` only verifies the signature and stores the
  event (`crates/stripe_inbox`); it calls no Stripe API, so a 500 means only
  that storing failed. Consumers in `src/outbound/stripe_consumers.rs` apply
  events in the background on every replica; their decisions are pure
  functions in `src/domain/stripe_consumers.rs`. See
  `docs/architecture/stripe-event-inbox.md`.
- A Stripe customer maps to an account by `User.stripeCustomerId`; only an
  unmapped customer is read from Stripe once and matched by email.
- A personal grant on a price that is neither a sold seat price nor in
  `teams::domain::model::LEGACY_PREMIUM_PRICE_IDS` (historical prices that
  keep Premium) dead-letters instead of guessing a tier. Revokes never fail:
  they remove the subscriber role and the subscription's own tier role
  (Premium for an unknown price), never another tier a team seat grants.
  Replay a cursor with
  `POST /internal/stripe_inbox/replay`, or every dead one with
  `POST /internal/stripe_inbox/replay_dead`; see
  `docs/runbooks/stripe-event-inbox.md`.

## Subscription billing status

`GET /user/stripe/subscription_status` includes nullable `billing` details for
personal subscribers and team owners/admins. Allocation and access policy live in
`service/subscription_status/billing_facts.rs`; the Stripe adapter supplies actual
recurring prices, quantities, upcoming invoice amounts and owning-domain facts.
Every member seat is a human seat row, and unmatched or ambiguous provider
quantities (a computer item left from before computers were free among them)
remain `other` rather
than invented per-account charges. Unsupported interval/price shapes have no
breakdown. Amounts preserve Stripe wire currency units, including its currency
exceptions; clients must use provider currency scaling. The recurring subtotal
excludes invoice adjustments; `nextInvoice.amount` is the actual provider amount
due and its date is absent when the provider supplies no payment/due date.

## Profile pictures

- `PUT /user/profile_picture` and `PUT /user/profile_picture/file` share
  `src/api/user/profile_picture_change.rs`: throttle to 1/sec/user (key
  `profile-picture-set`, 429), then publish `user.picture_changed`
  (`user_events`, topic `macro.users`) through `ApiContext::event_broker`
  after the DB write. `file_id` is set only on the file route; an empty url
  means removed (both `None`). A publish failure logs a warn and never fails
  the request. The 20/hour upload reservation limit is separate.
- `POST /user/profile_pictures` accepts API keys (`UserOrInternal`) and
  returns each picture's `url`; the SDK derives the file id from
  `<static>/file/<id>`.

## Subscription checkout

- `src/service/subscription_checkout.rs` owns introductory eligibility and
  checkout terms; its Stripe adapter reads every subscription status and page.
- `GET /user/stripe/trial_eligibility` reads the authenticated customer's
  eligibility without creating checkout. Any prior subscription disqualifies
  the first-subscription trial, including canceled or incomplete subscriptions.
  The trial is Pro only. Business and Max checkout is paid immediately, and a
  trialing Pro subscription that moves to either ends the trial and starts its
  billing cycle now. A team's first Business or Max seat does the same; seat
  changes on a subscription already trialing on one keep its trial.
- Nobody on a team pays for a plan of their own. A team owner's checkout buys
  one seat per member for the team; anyone else on a team gets 409 from
  `checkoutv2` and from `/user/stripe/plan` unless their team bills per seat
  (`refuse_team_member_purchase`). Joining a team ends a personal plan
  (`crates/teams`), and the Stripe consumer stamps the team seat's roles again
  after the personal revoke (`restore_member_seat_roles`).
  `subscription_status` reports `trialEnd` while the subscription is in its
  free trial; the first seat above Pro ends that trial at once.
- Checkout takes an `interval` (`month` by default). Pro is sold monthly only
  (400 for annual Pro); Business and Max monthly or annually. Seat prices are
  the optional `STRIPE_BUSINESS_{MONTHLY,YEARLY}_PRICE_ID` and
  `STRIPE_MAX_{MONTHLY,YEARLY}_PRICE_ID`; a plan with neither is not sold.
  Once `STRIPE_MAX_MONTHLY_PRICE_ID` is set, `STRIPE_MAX_PRICE_ID` (the
  original $200 monthly price) is legacy: its subscribers keep it and seats
  added to their item reuse it, while new monthly Max seats get the new price.
- Nonterminal subscriptions (including past due, unpaid, paused, and incomplete)
  require management; only canceled and incomplete-expired subscriptions allow
  replacement. Eligibility includes `existingSubscription` for recovery UI.
- Share checkout idempotency generations across every plan, interval and trial term. Reuse
  exact open offers; expire other open subscription sessions before replacement.
  Never advance a generation after an ambiguous provider failure. Complete the
  backend rollout before releasing clients that depend on these protections.
- Stripe can cache a create failure under its idempotency key. If no session
  becomes visible, retries deliberately retain that key: rotating it could double
  bill after an ambiguous create. Reconcile using the opaque customer, session,
  and idempotency fields in `billing.checkout` traces and Stripe request logs;
  recover an existing subscription, reuse a confirmed matching checkout, or
  expire a confirmed obsolete open session before retrying. If there is no session to reconcile, escalate to Stripe/support and
  wait for Stripe's key retention to expire (at least 24 hours). Never invent a
  fresh key solely to bypass a failed response.
- Keep eligibility reads and checkout validation on the same policy; the legacy
  `hasTrialed` flag tracks trials only and cannot identify paid-only customers.
- Deploy the eligibility endpoint before web clients that require it; otherwise
  the clients keep Pro checkout disabled until the lookup can succeed.

API-token exchange preserves verified incoming agent attribution; query/body
inputs cannot select an agent, and ordinary user credentials remain unattributed.

## Agent accounts

- An agent can do everything a person can, including inviting other agents. Do
  not gate general actions on `isAgent`; it changes signup and labeling.
  Passwords v1 separately requires human accounts. Only an agent can be an
  account manager, and an agent cannot be managed (`crates/account_manager`).
- Routes that mint credentials, link a sign-in, merge accounts, or delete the
  account use `AccountHolderOrInternal`, so an account manager's credential can't
  outlast its own revocation or lock the account's owner out, and a scoped
  code-mode run can't leave its scope.
- `User."isAgent"` is set in the FusionAuth `user.create` webhook, from
  `is_agent` on `/login/passwordless` (carried as FusionAuth user data) or a
  pending agent `team_invite`. Those agents skip the seeded content, Loops, and
  Meta. The webhook cannot see SSO state, so `is_agent` on `/login/sso` flags a
  new account in `/oauth/redirect` (`mark_agent`), after that content has started.
- The account exists before its email is verified, so an email signup's flag is
  provisional: a code request or SSO sign-in without `is_agent` reverts it
  (`revert_unconfirmed_agent`) until a key exists, setup is confirmed, or an
  agent invite is pending.
- `POST /user/agent_setup` joins the inviting team and mints the
  `Agent signup` API key when the account holds none. A repeat keeps that key
  (the agent may be using it) and answers without `api_key`; only
  `?rotate=true` replaces it. It is repeatable until `tutorialComplete` is true.
- `POST /user/profile_picture/file` reserves an SFS upload for API-key callers,
  since `static_file_service` cannot check keys. It caps a picture at 16 MB and a
  user at 20 uploads an hour, and signs the declared size into the upload URL so
  storage rejects any other size. `PUT` on that path takes the SFS
  id and accepts only the caller's PNG, JPEG, WebP, or GIF; it does not wait for
  the asynchronous upload event.

## Support channels

- A person's signup opens `Macro Support x <local part>` with every
  `MACRO_SUPPORT_EMAILS` member (`api/webhooks/user/create_user_webhook.rs`).
- A new team opens `<team name> x Macro` (`service/team_support_channel.rs`,
  wired as the teams `TeamWelcome`): a connected teams channel shared by the
  team and Macro's team, which is the team the `JULIA_EMAIL` sender is on.
  With no such team (most local stacks) it is skipped with a warning; Macro's
  own team gets none. That sender posts the welcome; only the creator is
  notified.

## Gotchas

- The email sign-in (`POST /login/passwordless`, `GET /oauth/passwordless/{code}`) refuses an agent's program (`middleware::refuse_program_sign_in`, 403): one that reads the code from the user's inbox would hold the session. These routes take no credential: inside the sandbox every request carries `x-macro-code-execution`, which is the guard; a sent credential signed for an agent or routine refuses too, though a program outside the sandbox can send none. A credential that does not verify counts as none, so a person with a stale session still signs in.
- `POST /login/passwordless` creates an unknown address's account before anyone
  has used a code, and FusionAuth calls it verified. Its FusionAuth user data
  carries `emailCodeSignup`, so the `user.create` webhook records the address
  unverified and skips the domain team; the request's referral code rides in
  the code's state. The first code used (`GET /oauth/passwordless/{code}`)
  marks the address verified and, only for that call, joins the domain team and
  tracks the referral before the session starts
  (`src/service/user/email_code_signup.rs`). Never grant anything on the code
  request alone.
- `POST /user/agent_setup` refuses an agent's program or a bot (`middleware::refuse_program_agent_setup`, 403): it returns the agent account's lasting API key, and with `rotate` revokes the old one. The operator finishes setup in the browser, signed in as the agent.
- `POST /link/gmail` and `POST /link/github` refuse an agent's program or a bot (`middleware::refuse_program_link`, 403): the consent URL they return works in any browser, and whoever finishes it gets a sign-in on this account. A person links in Settings. The callback is not bound to the browser that started the link; binding it is the deeper fix.
- `GET /jwt/macro_api_token` refuses a program (`macro_authorization::is_program_run`, 403): it would turn a run's minute-long credential into an hour-long token the model can read. A person's session or API key still exchanges.
- Match Google link email display names without ASCII case sensitivity: FusionAuth preserves Google's capitalization, while Macro normalizes email addresses. Keep refresh, token lookup, removal, and grant relocation consistent.
- `/mobile-welcome-email` copies allowlisted ad parameters from the capture
  request onto the desktop signup link and always sets
  `signup_flow=mobile_email`. The web app keeps that set on the PostHog person
  when the account is identified. Do not take `signup_flow` from the request.
- Answer third-party failures as 502/503, not 500: match
  `GithubError::Upstream(error)` before a route's 500 catch-all, and answer a
  `FusionAuthClientError` whose `upstream()` is set with that error's
  `into_response()`. Document 502/503 with `UpstreamErrorResponse` in the
  route's `utoipa::path`.
- Name-lookup spans record batch counts, never request bodies: Macro user IDs contain email addresses.

- Fail closed if team cleanup encounters an external chat: external chats require human ownership.

- GitHub reconnect preserves the current link until OAuth completes. A different
  account returns 409; disconnect first to switch accounts. Missing grants report
  reauthentication; GitHub or FusionAuth outages answer 502/503, and other
  failures remain server errors.
  Deploy grant-refresh support before releasing clients that omit the pre-OAuth
  disconnect; older callbacks leave an existing grant unchanged.
- `/internal/google_access_token` answers 403 for every grant Google refuses
  for this user (`InvalidGrant`, and `GrantBlocked` for policy codes such as
  `access_not_configured`); email and calendar callers then mark the link for
  reauthorization instead of retrying. Keep it 4xx: a 500 makes callers retry
  and trips the HTTP server-errors monitor. Macro's own OAuth client failing
  (`invalid_client`) stays a 500.
- `/internal/microsoft_access_token` answers 401 for a grant whose refresh
  Microsoft refused (`ReauthorizationRequired`, `MissingPermissions`). A
  refusal is recorded in `refresh_refused_at`, never a revocation: the grant
  answers 401 without asking Microsoft for `REFUSED_REFRESH_RETRY` (an hour),
  then refreshes once more, and a refresh that works clears it. Only a
  disconnect or a replacing grant revokes (`revoke_released_grant`).
- FusionAuth reports a link owner that was deleted as `UserDoesNotExist`. That
  user has no links or grants left, so answer the route's "not linked" outcome
  (404 no grant, 200 for an idempotent removal), not a 500.
- Develop admits new accounts only for `@macro.com` and allowlisted addresses;
  `DEVELOPMENT_BYPASS_SIGNUP_ALLOWLIST=true` opens it to everyone. See
  `README.md` before changing signup behavior.
- Denial responses and policy errors must never disclose configured allowlist
  addresses; never paste operational addresses into code, logs, or docs.
- New Outlook connections need the deployment switch
  `OUTLOOK_CONNECTIONS_ENABLED` and the user's PostHog flag `enable-outlook`
  (`src/domain/microsoft.rs`), read with `crates/feature_flags` for the Macro
  user id the web app identifies with. `/link/email/providers` answers
  `outlook: false` and `/link/outlook` answers 404 for a new connection when
  either is off; reconnecting an inbox reads neither. A failed flag load
  closes new connections and logs one warning. Without `POSTHOG_API_KEY`
  (tests), or with a blank one, the switch alone decides. A local stack that
  runs the Outlook emulator blanks the key for this service
  (`xtask_local`'s `microsoft_emulator.rs`): its placeholder key cannot load
  flags. Each decision is the
  `outlook.flag` span field (`on`, `off`, `error`, `unconfigured`).
- A Gmail connect for a mailbox with no account of its own links the mailbox's
  Google identity to the connecting account, and FusionAuth binds an identity to
  one user. The Google callback records on the attempt whether it created that
  link (`identity_link_created`); when the attempt ends without an inbox
  (`/email/init` refuses it, marking `refused_at`, or it lapses after 24 h), the
  5-minute `domain::google_identity_links` round releases the link, unless the
  address now has an account of its own or the requester holds the inbox, then
  drops the attempt. While the requester has another attempt for the address
  under way (past the callback, neither refused nor lapsed), the round defers:
  that retry's callback found the link and may be connecting with it. Read the
  retry before the inbox: a connect commits its inbox before it drops its
  attempt. A link that existed before the attempt is never released.
- `/oauth2/{provider}/callback` verifies two signed `state` kinds
  (`src/account_link_state.rs`): account links, which expire, and Microsoft
  admin-consent returns, which do not. A consent screen that ends without a
  code redirects a link flow to its `original_url` with `email_link_error`
  (`admin_consent_required`, `cancelled`, `failed`); only the `AADSTS` code
  from `error_description` is logged, never the description. A Gmail or
  Outlook link that fails after the consent returns the same way
  (`LinkFailure` in `src/api/oauth2.rs`): an attempt gone before or while the
  callback ran is `expired`, Outlook's `MissingPermissions` is
  `admin_consent_required`, `OwnershipConflict` is `identity_conflict`, and
  anything else (a failed code exchange, a database error reading the attempt)
  is `failed`. Only a link without a usable return URL, a state naming another
  user's attempt (403), and GitHub keep the error body.
- Gmail and Outlook connects share one cap on pending attempts:
  `PENDING_INBOX_LINK_CAP` (5 in 24 h, every provider's rows, refused ones
  not counted), checked by `macro_db_client::in_progress_user_link::begin_inbox_link`
  under the user's advisory lock. Starting a connect first releases the
  user's earlier attempts for that provider that never came back (Google: no
  `linked_email` yet; Outlook: not claimed), skipping one its callback has
  locked; attempts that came back stay. GitHub rows share the
  `email_provider` default `GMAIL`, so a Google attempt is told apart by its
  non-empty `requested_google_scopes`. The 429 body
  (`TooManyPendingLinksResponse`) carries `retry_at`, when enough attempts
  lapse. A Gmail or Outlook consent finished after its attempt expired or was
  released returns to its `original_url` with `email_link_error=expired`;
  GitHub keeps its error body.
- A Google consent that asked for the mailbox but came back without
  `gmail.modify` (the user left the Gmail boxes unchecked) is refused in the
  Google callback before any identity-provider link is written or replaced:
  the pending row is deleted, the partial grant is revoked at Google so the
  next consent screen lists every scope again, and the flow returns with
  `email_link_error=gmail_not_granted`. Google's revocation drops the account's
  whole grant to Macro, so it is skipped when an inbox for that address still
  works (`needs_reauth` false); the refusal stands either way. Mirrors
  Outlook's required-scope check in `src/domain/microsoft.rs`; Macro has no
  mailbox-less link for either provider.
- `/oauth/redirect` without a code logs `auth_handoff_failure=missing_code`
  with FusionAuth's error. When the state names an allowed `original_url`, it
  sends the browser back there with `sso_error` (`admin_consent_required`,
  `cancelled`, `failed`), and the sign-in page opens on email-code sign-up;
  otherwise it answers "Sign-in failed". `invalid_origin`
  ("Invalid origin uri <origin>") means the page that sent the browser to
  FusionAuth is missing from `infra/stacks/fusionauth-instance/origins.ts`;
  these failures carry no user id. When the identity provider itself returns
  an error (a declined consent) or a reconcile lambda refuses the sign-in,
  FusionAuth 1.62 shows its own error page instead and never comes back here.
- `/login/sso?idp_name=microsoft` adds `prompt=select_account` to FusionAuth's
  authorize URL, which FusionAuth passes on to Microsoft: the `microsoft` IdP
  discovers its endpoints from its issuer, so its own authorize URL can't
  carry the prompt. That IdP's reconcile lambda
  (`infra/stacks/fusionauth-instance/templates/reconcile_microsoft_signin.js`)
  refuses any sign-in whose verified id_token lacks `xms_edov: true` (the
  email's domain verified by Microsoft), so FusionAuth creates or links no
  user on an unverified address.
- A session code (`/session/login/{session_code}`, the native and dev-proxy
  SSO handoff) redeems once: `take_mobile_login_session` reads and deletes it
  in one Redis script, so concurrent redemptions yield one success. A failed
  token refresh puts it back for the rest of its 5 minutes, so client retries
  of a 500 work. Never record the code, the redirect URL carrying `token=`, or
  a refresh token in spans, logs, or `Debug`; the span records `outcome`.
- `POST /logout` (POST only) needs no valid access token: clients usually
  sign out after theirs expired, and requiring one left the cookies and a
  working refresh token on the device. It always answers removal cookies
  (`Max-Age=0`), then tries to end every FusionAuth SSO session
  (`end_sso_sessions`) of the FusionAuth user (`sub`) that the request's
  access token (header or cookie) names, when FusionAuth issued that token
  for this application, expired or not
  (`fusionauth_user_of_access_token_allow_expired`); a made-up token costs
  no FusionAuth call. That step is best-effort: a FusionAuth failure, or the
  whole step taking over 10 seconds, is logged and the response is still
  200, so a 200 does not confirm the sessions ended. The native apps sign in
  through a system browser whose `fusionauth.sso` cookie they cannot clear
  (on iOS once the sign-in sheet shares Safari's cookies,
  `ephemeralSession: false` in `native-auth.ts`); without this the next
  sign-in reuses the old account. It revokes no refresh token: a native
  sign-in gives the app the same refresh token the system browser got in its
  cookies, so revoking it would sign the other one out too, and other devices
  stay signed in. FusionAuth's `/oauth2/logout` called from the server ends
  nothing: it needs the browser's cookie. Anyone holding one of a user's
  access tokens, however old, can end that user's SSO sessions, which only
  makes their next browser sign-in ask again. A browser `Origin` gets 403
  unless `macro_cors::is_allowed_origin` allows it, it is one of the native
  webviews' (`tauri://localhost`, `http(s)://tauri.localhost`: the native
  HTTP plugin sends it, and Android and Windows use https), or it names the
  request's own host (`Host`, or the HTTP/2 authority; any case: a local
  stack's proxy, a tunnel), so another site can't sign a visitor out. A
  request with no `Origin` but `Sec-Fetch-Site: cross-site` gets 403 too;
  one with neither (not a browser) is allowed. The `auth.logout` span records
  `fusion_user_id` (the opaque FusionAuth user a token named) and
  `sso_sessions_ended`, never the token.
- When the FusionAuth JWT populate lambda fails (its `fetch` to
  `/webhooks/user/jwt` times out after 2 s or gets a non-200), FusionAuth still
  issues the access token, just without the Macro claims. `/jwt/refresh`
  refreshes such tokens instead of rejecting them, and warns when FusionAuth
  returns one. It answers 429 for one issued under 30 s ago, so client retries
  (websocket reconnects refresh on every attempt) can't turn a lambda outage
  into a FusionAuth refresh per retry.

## Related

- Rules: `.agents/rules/config-and-service-urls.md`,
  `.agents/rules/rust/security.md` · Skill: `new-service`

- The HTTP boundary validates optional signed agent correlation without changing existing authorization.

## Team vault cleanup

- Supply the Passwords metadata and team-computer release ports to the existing
  owned-entity cleanup adapter; group internal HTTP endpoints and the fleet-wide
  key in `TeamOwnedEntityCleanupConfig`. Authoritative empty teams skip vault RPC;
  retained data requires acknowledged DSS
  namespace purge before `clear_team` lists or purges ordinary entities. Recheck
  emptiness under the existing team lease and retain its guard in `ClearedTeam`
  through team deletion; drop it before DSS RPC if data appeared.
- Account deletion and agent removal (team_agents) delete an agent's email
  mailbox through email_service (`outbound/agent_mailboxes.rs`): deletion
  fails and is retried if that fails; removal goes on and logs it. Team
  admins' oversight reads the mailbox (never makes it) through
  `team_agents::outbound::email_service_mail` and prices the agent's costs
  through ai_billing with `team_agents::outbound::billing_model_costs`.
- Agent removal (team_agents) removes and revokes the agent's connections
  through document cognition's internal connectors route
  (`outbound/agent_connections.rs`, `DELETE /internal/connectors/user/{id}`);
  a failure fails the removal, which the admin retries. Account deletion
  does not call it yet: there the rows go by FK cascade, unrevoked upstream.
- Keep account deletion and membership compensation independent of vault items;
  team items retain their immutable creator after a person leaves.
- Account deletion queues contacts `user_deleted` just before deleting each
  profile (a retry no longer lists a deleted profile). The contacts worker
  refuses it while the profile exists; after 5 receives it moves to
  `contacts-dlq-<stack>` with no replay, which happens only when the profile
  was never deleted, and a retried deletion queues it again. It, the teams `directory_changed`
  sends and the channel interactions share one `ListWritesGate`
  (`contacts-list-writes`, service context `contacts-list-writes`), so they are
  no-ops until the flag is on; legacy contacts messages are not gated.
- Account deletion passes each step the canonical lowercase profile id, but
  some older `"User"` ids keep capitals. The profile delete matches the
  account's profiles case-insensitively; team removal and DSS item deletion
  still match the id exactly, so they skip rows stored under a capitalized id.

- Compose `FlaggedCrmAccessRollout` from the shared flag provider for team CRM
  preference writes. `enable-crm-member-access-changes` is evaluated freshly for
  service context `team-crm-member-access`; missing configuration, a missing/off
  flag, or evaluation failure answers 503 before updates. Keep it off until all
  membership-removal writers preserve CRM preferences and all access consumers
  are upgraded. No environment bypass applies.
