# account_manager

Lets an agent account manage a person's account: either side asks in their DM,
the other approves, the agent claims a credential once, and the managed account
revokes it from settings. Status changes in `pg_account_manager_repo.rs` are
single conditional writes, so races resolve in the database. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

Not here: authenticating with a manager credential → `macro_authorization`
(`CredentialOrigin::AccountManager`, `AccountHolderOrInternal`); the card UI →
`apps/web/src/features/account-manager`.

## Checks

- `cargo test -p account_manager_core -p account_manager_inbound -p account_manager_outbound --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- Asking, approving and claiming refuse an agent's program
  (`macro_authorization::is_program_run`, 403): approval hands another
  account a lasting credential. An agent asks and claims with its own API key,
  which signs no agent; declining, revoking and reads stay open to programs.
- A manager's credential counts as an agent's program, never the person
  (`CredentialAttribution::AccountManager`): every person-only guard refuses
  it, sends and creates need a quoted `userConfirmation`, and responses hide
  Macro sign-in emails from it.
- The manager is always an agent and the managed account always a person:
  no chains, and no message can talk an agent into giving up its own account.
  Whichever side didn't ask responds; a manager may accept with its API key.
- The person's side (asking to be managed, approving) needs their own
  signed-in session (`CallerSignIn::PersonalSession`: `Session` origin, no
  program attribution); their API key, an API JWT or a program can't. The
  agent's side (asking, accepting, claiming) uses its own API key. Declining
  stays open to any credential.
- A manager must be the agent teammate (`team_agents`) of a team the person
  is on (`share_team`), checked at request, approval and claim. When either
  leaves, `macro_authorization` stops resolving the credential at once, and
  the next read, approval or claim of the grant revokes it (`settle`).
- Grant reads carry `managerProfile` (team, creator): the card shows who the
  agent is, not just a display name anyone can pick.
- A credential is a normal `mak_` key to the SDK but lives here, not in
  `"UserApiKey"`, so it never shows in the API Keys tab or counts toward its
  limit. Only its hash is stored.
- Every route here, and every `AccountHolderOrInternal` route (API keys, token
  exchange, bot tokens, pairing approval, account links, merges, deletion),
  refuses a manager credential. A new route that mints a lasting credential,
  changes who can sign in, or deletes the account must use that policy too.
- The card carries only the grant id and reads the rest from the server,
  which answers only the two accounts.
- Revocation stops the credential at once but doesn't undo what the manager
  created.
