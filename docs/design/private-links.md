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
  same token; at most 200 links per item. The row grants nothing.
- **Path**: an in-app path with a segment equal to the item's id. Its query
  keeps only keys that say where on the page to open (a message, comment, PDF
  position, database row, a pane's `s0.*` view state); anything that starts
  something (`join_call`) is dropped. The web app checks the path against the
  agent-navigable route table again before opening it.
- **Create** (`POST /private-links`, document storage): the caller must be
  someone the link would open for. A public link isn't enough, since the same
  item shares one token and making it would tell an outsider which item a
  token points at.
- **Open** (`GET /private-links/{token}`): returns `{ path }` only when
  `entity_access`'s `has_access_beyond_public_link` says yes. Otherwise 404,
  identical for an unknown token, and any refusal from the access check reads
  the same.
- **Access without link shares** (`crates/entity_access`): reuses
  `get_access_level` and the `entity_access` grants table. For kinds a public or
  team link share can open, directly or through a parent (documents and tasks,
  chats, folders, calls, agent sessions, task projects, email threads, forms,
  databases), only an `entity_access` grant on one of the viewer's sources
  (user, team, channel, which also carries owners, shares, team and channel
  shares and project membership) counts. Kinds with no link to share
  (channels, calendar events, CRM records and pipelines, routines) need only a
  level. It never compares with the signed-out level, because inherited link
  access (an agent session from a public call, an attachment from a public
  document) applies only to signed-in users.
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

- Access that comes only from a team link share ("anyone on the team with the
  link") or from a parent without a grant of its own (an email attachment
  reached through its thread, a session reached through its call) doesn't open
  a private link; the person can still use the ordinary URL.
- A path names the item's id but isn't tied to its type, so a link can open
  another page that shows the item (a task inside its project). That page runs
  its own access check.
- The no-access page has no Request access button yet: the viewer asks whoever
  shared the link. A request made through the token would be a follow-up.
