# share_permission_db_utils

Standalone SQL helpers for `SharePermission` and `ChannelSharePermission` rows
(team link-share defaults, team sharing), for callers that need them without a
full domain crate. Authorization lives in `entity_access`.

- `get_team_default_link_share` lets the strongest membership win for
  multi-team users, mirroring `entity_access::get_user_team`.
- `update_link_share` refuses any link-share change under an agent session
  scope that may not share (`entity_access_db_utils::scoped_grants`).
- `external_chat.share_permission_id` uses the standard permission lookup and
  the canonical explicit team-sharing helpers.
