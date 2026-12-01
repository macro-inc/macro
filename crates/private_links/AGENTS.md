# private_links

## What it is

Private links (sharing): `/app/l/<token>` links to any Macro item that open only
for a signed-in viewer who can see the item through Macro's own permissions
(owner, share, team, channel, project), never through its public link, and that
say nothing about the item to anyone else. Agents put them in GitHub PRs.
Document storage mounts the router at `/private-links`.

## How it works

`POST /private-links` stores `(entity_type, entity_id, path)` under a random
token once (repeats return the same token, at most `MAX_LINKS_PER_ITEM` per
item) after checking the caller is someone the link would open for. `GET /private-links/{token}` returns the in-app `path` only when
`entity_access`'s `AccessBeyondPublicLink` says yes; a missing token and no
access both answer 404. The web app then opens `/app<path>`.

## Start here

- `src/domain/service.rs`: create and resolve rules.
- `src/domain/models/app_path.rs`: which paths a link may hold.

## Scope

- Owns: the `private_links` table and its routes.
- Not here: access rules → `crates/entity_access`; public link sharing
  (`SharePermission.linkShare`) is untouched and stays in the sharing code.

## Checks

- `cargo test -p private_links` (`SQLX_OFFLINE` unset; needs a migrated MacroDB).

## Gotchas

- Never return anything from resolve beyond the path, and never make the 404
  for "no access" differ from the 404 for "no such link".
- A path must name the item's id and keeps only `LOCATION_KEYS` in its query
  (`join_call` and the like are dropped); the web app also checks it against
  its agent-navigable route table before opening, so links can't land on
  side-effect pages.
- Create needs the same access as open. Allowing anyone who can see the item
  (public link included) would let an outsider learn which item a token names.
