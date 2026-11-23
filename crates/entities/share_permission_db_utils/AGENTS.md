# share_permission_db_utils

## What it is

Part of shared infrastructure (sharing and permissions). Small SQL helpers
for `SharePermission` and `ChannelSharePermission` rows — specifically
team-level link-share defaults and team sharing.

## Start here

- `src/lib.rs`: `get_team_default_link_share` — resolves a user's team's
  link-share preference, with the strongest membership winning on multi-team
  users (mirrors `entity_access::get_user_team`).
  `update_link_share` refuses any link-share change under an agent session
  scope that may not share (`entity_access_db_utils::scoped_grants`).
- `src/team_share.rs`: team share-permission helpers.

## Scope

- Owns: a handful of standalone SQL queries against `team`/`team_user` and
  the share-permission tables, for callers that need them without pulling in
  a full domain crate.
- Not here: authorization decisions or general entity access → `entity_access`,
  `entity_access_db_utils`; a user's own role/permission grants →
  `roles_and_permissions`.

## Boundaries

- `src/sql_types.rs` owns private access-level and TEXT link-share codecs.
  Convert rows to neutral values before team-state validation and return
  public values to callers; string-based link updates remain unchanged.
- Depends on: `entity_access_db_utils`, `permissions_types`, `macro_user_id`,
  `macro_uuid`, `model_owner`.
- Used by: `agent_session`, `call`, `channels`, `chat`, `databases`, `documents`,
  `initiative`, `projects`.

## Recipes

- Add a query: `src/lib.rs` or `src/team_share.rs` (follow the existing
  `sqlx::query!` + doc-comment style) → fixtures in `fixtures/` if a new
  table shape is needed → test in the sibling `test.rs`.

## Checks

- `cargo test -p share_permission_db_utils` (`SQLX_OFFLINE` unset).

- `external_chat.share_permission_id` uses the standard permission lookup and canonical explicit team-sharing helpers.

## Related

- Rules: `.agents/rules/rust/db.md`, `.agents/rules/rust/architecture.md` (CS-27)
