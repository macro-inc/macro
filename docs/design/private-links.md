# Private links

A private link is a shareable URL, `/app/l/<token>`, for any Macro item. It
follows Macro's access rules, not public link sharing: it opens only for a
signed-in person who can already see the item through Macro's own permissions
(owner, explicit share, team, channel membership, project), and it tells anyone
else nothing, not the item's name, kind or id. Agents and factories use it to
reference Macro items from places like GitHub pull requests.

## Why not the ordinary app URL

`/app/md/<id>` carries the item's id. If the item also has a public link
("anyone with the link"), that URL opens it for anyone, so pasting it outside
Macro shares the content. A private link carries an opaque token instead, and
opening it never counts the public link.

## Design

- **Storage** (`crates/private_links`, table `private_links`): `token`
  (22 random alphanumerics), `entity_type`, `entity_id`, `path` (the in-app path
  that shows it, relative to `/app`), `created_by`. Unique on
  `(entity_type, entity_id, path)`, so copying the same link again returns the
  same token. The row grants nothing.
- **Create** (`POST /private-links`, document storage): the caller must be able
  to see the item. The path must be an in-app path naming the item's id.
- **Open** (`GET /private-links/{token}`): returns `{ path }` only when
  `entity_access`'s `has_access_beyond_public_link` says the viewer can see the
  item without the public link. Otherwise 404, identical for an unknown token.
- **Access beyond a public link** (`crates/entity_access`): reuses the existing
  checks. The viewer's level and the signed-out (public link) level come from
  `get_access_level`; a level above the public link's, or any level when there
  is no public link, comes from somewhere else. When the two are equal, only an
  `entity_access` grant on one of the viewer's sources (user, team, channel)
  proves another path; without one the answer is no.
- **Web app**: `/app/l/<token>` resolves the token once the viewer is signed in,
  checks the path against the agent-navigable route table (no side-effect pages),
  and replaces itself with the item's page. Without access it shows a generic
  "You don't have access" page. Signed out, it asks to sign in. The page title
  never changes. "Copy private link" sits beside every "Copy link", behind the
  `enable-private-links` flag.
- **SDK**: `macro.privateLinks.create(item)` takes any handle with a page
  (document, task, channel, message, chat, project, initiative, agent session,
  email thread, database, call) and returns the URL; code mode and the MCP tools
  list it under its own `private_links` entity.

## What does not change

Public link sharing (`SharePermission.linkShare`, its settings, routes and
access) is untouched: public links still open for anyone, and the ordinary
Copy link still copies the ordinary URL. `crates/entity_access/tests/beyond_public_link.rs`
pins that.

## Limits

- An item whose only non-public path isn't an `entity_access` grant at the same
  level as its public link (a team link share on a publicly linked item, an
  email attachment reached through its thread) answers no; the person can still
  use the ordinary URL.
- The no-access page has no Request access button yet: the viewer asks whoever
  shared the link. A request made through the token would be a follow-up.
