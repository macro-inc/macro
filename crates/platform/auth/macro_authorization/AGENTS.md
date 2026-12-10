# macro_authorization

Authenticates user, bot, internal-service, harness and user-API-key credentials
into a typed principal with its `CredentialOrigin` and signed attribution.
The `src/lib.rs` table says which principals each `AuthorizationPolicy` admits;
read it before choosing or adding an extractor. Whether a principal may act on
an entity is an entity-access receipt in the calling domain, not this crate. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- Never assume a session: `validate_credential` and `authorize_identity` have
  no defaults, and personal-session-only capabilities test `origin == Session`
  with no agent attribution, never request headers.
- Routes where only a person may decide, answer or approve, or that return a
  new credential's secret, refuse anything but `Person` through
  `is_program_run`; sign-in routes answer `PROGRAM_SIGN_IN_REFUSAL`. Routes
  that only ask a program to confirm use `is_agent_run`, which leaves owner
  routine steps alone. The program header alone never holds.
- An account manager's credential is `CredentialAttribution::AccountManager`
  whatever else it carries: never `Person`, so both `is_program_run` and
  `is_agent_run` count it. `request_is_program` resolves a user API key to
  tell (a person's own key and a manager's are both `mak_`) and keeps the
  answer on the request, so the route's own authorization doesn't look it up
  again.
- A routine step running as its owner signs only `routine_id`: never test
  `agent_id` alone for "is this a person". An artifact's page signs
  `artifact_id`, which `attribution()` reads first as `Artifact`; both
  `is_program_run` and `is_agent_run` count it.
- Use `AccountHolderOrInternal` on anything that mints credentials, changes
  sign-in, deletes the account or changes its managers: it excludes account
  managers and scoped Macro API tokens (`agent_scope` or `artifact_id`).
- A manager credential resolves only while its grant is active and the
  manager is the agent teammate of a team the managed person is on
  (`find_key_owner`); leaving the team stops it without a write.
- Read the credential only through
  `macro_auth::credential::request_credential`. Conflicting explicit
  credentials are 400 `conflicting_credentials`; an ambient cookie beside
  another credential is not a conflict.
- A valid principal the policy doesn't admit is 403, not 401.
- Spans record `auth.credential` and the opaque `auth.principal_id`; never the
  user id or its hash: it is an email.
- Bot and user-API-key authorizers are required (`NoBotAuthorizer`,
  `NoUserApiKeyAuthorizer` opt out); services with MacroDB wire the `Pg*`
  ones, as `services/calendar_service` does.
- Layer `rewrite_program_json` inside compression so it reads the handler's
  JSON.
- `mark_harness_token_used` writes at most once a minute and skips a locked
  row; never make it a per-request `UPDATE`.
