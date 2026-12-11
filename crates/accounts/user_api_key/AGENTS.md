# user_api_key

Creates, lists and deletes a user's API keys (`"UserApiKey"`). Authenticating
a request with a key (`x-macro-user-api-key`) lives in `macro_authorization`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

- The routes refuse an account manager's credential (`AccountHolderOrInternal`),
  whose hash lives in `account_manager_grants`, not `"UserApiKey"`.
- `POST /user-api-keys` refuses an agent's program
  (`macro_authorization::is_program_run`, 403): the key would reach the model,
  and it is a credential without the program's agent claims.
- Optional `expires_at` (`NULL` = never expires) is validated in the domain
  service (`> Utc::now()`) and enforced on lookup in both
  `PgUserApiKeysRepo::find_user_id_by_key` and
  `PgUserApiKeyAuthorizationRepo::find_key_owner`. Expired keys remain listed
  and count toward `MAX_KEYS_PER_USER` until the user deletes them.
