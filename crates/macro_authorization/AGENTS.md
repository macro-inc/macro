# macro_authorization

## What it is

Transport-independent authentication for nearly every authenticated service:
it validates user, bot, internal-service, harness and user-API-key
credentials into a typed principal. The `axum` feature exposes extractors
keyed by policy.

## Start here

- `src/lib.rs`: the extractor and policy table (which principals each
  `AuthorizationPolicy` admits, and its narrowed output); read it before
  choosing or adding an extractor.
- `src/domain/service.rs`: `MacroAuthorizationServiceImpl`; bot and
  user-API-key authorizers are required (`NoBotAuthorizer`,
  `NoUserApiKeyAuthorizer` opt out).
- `src/inbound/axum.rs`: extractors and the rejection type.
- `src/inbound/axum/program.rs`: `is_program_run` and `is_agent_run`.
- `src/outbound/pg_harness_authorization.rs` and its bot and user-API-key
  siblings: Postgres repos (feature `postgres`).

## Scope

- Owns: authenticating a caller into a typed principal with its
  `CredentialOrigin` and signed attribution, and the bot scope header
  contract.
- Not here: whether that principal may act on an entity; that is an
  entity-access receipt in the calling domain.

## Boundaries

- Depends on: `macro_auth`, `bot_id`, `bot_token`, `harness_id`,
  `harness_token`, `model_user`, `model-error-response`.
- Used by: essentially every authenticated HTTP surface.

## Recipes

- Add an axum policy: its `AuthorizationPolicy` impl and narrowed output in
  `src/inbound/axum.rs` → the `lib.rs` table → re-export both.
- Wire a service with MacroDB: `PgBotAuthorizer` and `PgUserApiKeyAuthorizer`
  in the composition root, as `services/calendar_service` does.

## Checks

- `cargo test -p macro_authorization`

## Gotchas

- Never assume a session: `validate_credential` and `authorize_identity`
  have no defaults, and personal-session-only capabilities test
  `origin == Session` with no agent attribution, never request headers.
- Routes where only a person may decide, answer or approve, or that return a
  new credential's secret, refuse anything but `Person` through
  `is_program_run`; sign-in routes answer `PROGRAM_SIGN_IN_REFUSAL`. Routes
  that only ask a program to confirm use `is_agent_run`, which leaves owner
  routine steps alone. The program header alone never holds.
- A routine step running as its owner signs only `routine_id`: never test
  `agent_id` alone for "is this a person".
- Use `AccountHolderOrInternal` on anything that mints credentials, changes
  sign-in, deletes the account or changes its managers: it excludes account
  managers and scoped Macro API tokens.
- Read the credential only through
  `macro_auth::credential::request_credential`, as the agent scope check does.
  Conflicting explicit credentials are 400 `conflicting_credentials`; an
  ambient cookie beside another credential is not a conflict.
- A valid principal the policy doesn't admit is 403, not 401.
- Verified credentials record `auth.credential` and `auth.principal_id`
  (opaque) on the request span. Never record the user id or its hash: it is
  an email.
- Layer `rewrite_program_json` inside compression so it reads the handler's
  JSON.
- `mark_harness_token_used` writes at most once a minute and skips a locked
  row; never make it a per-request `UPDATE`.

## Related

- Rules: `.agents/rules/rust/security.md`, `.agents/rules/rust/architecture.md`
