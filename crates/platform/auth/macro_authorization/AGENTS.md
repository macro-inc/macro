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
  `is_agent_run` count it. `request_is_program` resolves a user API key once
  and keeps the answer on the request for the route.
- A routine step running as its owner signs only `routine_id`: never test
  `agent_id` alone for "is this a person". An artifact's page signs
  `artifact_id`, which `attribution()` reads first as `Artifact`; both
  `is_program_run` and `is_agent_run` count it.
- Use `AccountHolderOrInternal` on anything that mints credentials, changes
  sign-in, deletes the account or changes its managers: it excludes account
  managers and scoped Macro API tokens (`agent_scope` or `artifact_id`).
- Wrap the policy in `NotAccountManager<_>` (or call `refuse_account_manager`)
  on anything that outlasts a manager's revocation (webhooks, public links,
  access grants, invites, devices, connectors, bots, owner routines), moves
  money, or can't be undone: 403 by origin. Other routes serve a manager.
- A manager credential resolves only while its grant is active, unexpired,
  used in 7 days and the agent shares a team with the person (`find_key_owner`);
  it is held to its grant's scopes ([`inbound`](inbound/AGENTS.md)).
- Read the credential only via `macro_auth::credential::request_credential`;
  conflicting explicit ones are 400 (an ambient cookie isn't one).
- A valid principal the policy refuses is 403, not 401.
- Spans record `auth.credential` and opaque `auth.principal_id`, never the
  user id (an email) or its hash.
- Bot and user-API-key authorizers are required (`No*Authorizer` opts out);
  MacroDB services wire the `Pg*` ones.
- Layer `rewrite_program_json` inside compression (it reads handler JSON).
- `mark_harness_token_used` writes at most once a minute, skipping a locked
  row; never a per-request `UPDATE`.
