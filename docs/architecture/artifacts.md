# Artifacts

An artifact is an HTML page an agent writes and saves as a Macro document.
This page covers what is built: the document type, versions, where files
live, how a page is served and framed, the content token, sharing, and the
agent surface, an artifact's own database, shared reads and public links.
The product design and the phases still to come are in
[the artifacts platform design](../design/artifacts-platform.md); this is
phase 2 (static artifacts), phase 4 (its own database), phase 5 (shared
reads) and phase 6 (public links). Code: `crates/artifacts`, hosted by
`services/document_storage_service`, and `apps/web/src/features/block-artifact`.

Everything here is behind the `enable-artifacts` flag: the web app hides the
block and its creation, and the backend refuses to create, save or restore
for a person without it. Reading and viewing an artifact someone shared stay
open; a flag is never an access check.

## An artifact is a document

An artifact is a `Document` with file type `artifact` (mime
`application/x-macro-artifact`, file association `Artifact`, route
`/app/artifact/<id>`). Sharing, Drive, Recent, search by name, comments and
mentions are the document ones. There is no artifact entity type. The
`artifacts` table holds only what a document does not, one row per artifact,
written when it is created: `database_id` (its own database), the remix
origin and the gallery listing.

- Only the artifact domain creates one, through the documents domain's
  creation use case (`DocumentCreator::create_artifact`), so owner, folder,
  activity and access grants match every other document. The documents
  service refuses any other create or upload naming the type.
- Copying an artifact and its object location (`location_v3`) are refused:
  its body is its version history, read through `/artifacts`.

## Versions

```text
artifact_versions
  document_id → "Document"(id) ON DELETE CASCADE, number (1, 2, 3 …)   PK
  files     {"index.html": {"sha256", "size", "contentType"}, …}
  scenes    [{"id", "title", "path"}]
  runtime   the runtime contract the page was written for ("1")
  declares  {"props": {...}, "database", "shared": [...], "modelCalls"}
  message, user_id (the person), bot_id (the bot acting for them), created_at
```

- Versions are immutable. The served version is the highest number. Restore
  saves an old version's files, scenes, runtime and declarations again as a
  new number; history is never rewritten.
- A save names the version it was made from (`baseVersion`). Anything other
  than the current number is a 409, and so is losing the race for the next
  number: the insert only lands when `number - 1` is the current maximum, so
  numbers stay dense and two writers never overwrite each other silently.
- Every artifact is created with its version 1 in the same request. A create
  whose version cannot be saved removes the document.
- `runtime` pins the contract the serving edge injects (see
  [The runtime](#the-runtime)), so an old page keeps the runtime it was written
  for after a newer one ships.
- `declares` holds what Macro must know before the page runs: typed props an
  embed sets, the artifact's own database, the reads its owner shares, and
  model calls. It never lists the page's calls. Until each later phase lands
  with the code that enforces it, a declared model call is refused
  (`NotYetSupported` in `domain/manifest.rs`); each phase lifts its own line
  there. A declared database is `true` or a database id, and a save stores
  the id the artifact keeps (see [Its own database](#its-own-database)).
  Shared reads are accepted: `"shared": {"quotas": {"savedQuery": "<id>"}}`
  (names are lowercase slugs, at most 20), and declaring one shares nothing
  until the owner approves it (see [Shared reads](#shared-reads)).

Validation (`domain/manifest.rs`): `index.html` is required; at most 255
files, 16 MiB a file, 64 MiB a version; paths are relative, `/`-separated,
segments of letters, digits, `.`, `_`, `-` and `~` (so the browser resolves
them as the manifest names them, with nothing to escape); `__macro/` is
reserved; the content type comes from the extension, from an allowlist.
Scene ids are slugs, unique, and each opens an HTML file of the version.

## Files

Bytes live once per artifact under their hash, at
`artifacts/<document_id>/<sha256>` in DSS's document bucket. S3 checks the
SHA-256 on every put. A save may reuse a file of the version it was based on
by naming its `sha256` instead of sending bytes; any other hash is refused, so
one artifact can never reach another's files, and the check reads only the
base version it already loaded. Permanent deletion goes through the delete document
worker: version rows cascade with the `Document` row, and the worker deletes
the whole prefix.

## Its own database

An artifact that keeps data gets a normal Macro database, owned by the
artifact's owner, who opens it like any other. `artifacts.database_id` names
it (UNIQUE: one artifact per database).

- **Chosen once.** The first saved version that declares a database decides
  (`service/database.rs`): `true` creates one with
  `DatabasesService::create_database` for the owner, and an id attaches a
  database the owner owns. After that the artifact keeps it: `true` or its id
  names it, any other id is refused, and so is a database another artifact
  keeps. Otherwise an editor could attach someone else's table and hand it to
  everyone who can open the artifact. A database made for a create that then
  fails is removed with the document.
- **Not versioned.** A version that leaves the declaration out keeps the
  database; restoring an old version keeps the database the artifact keeps
  now (or makes a new one when the old was purged).
- **Derived access.** Everyone with View or Comment on the artifact reads the
  database, and Edit or Owner edits it, through one arm of each database
  access query (`crates/entity_access`, Soup's row reads). It stops when the
  artifact is trashed, and a link grants nothing, so a visitor never reads it.
- **Rows at "Can use".** `POST /artifacts/{id}/database/ops` takes Comment on
  the artifact and applies the batch with an internal receipt through
  `DatabaseRowWrites::apply_row_ops`, which refuses anything but row inserts,
  updates and deletes. Its body and every answer are those of
  `POST /databases/{id}/ops`, so the frame sends a page's own-database call
  there unchanged. It is refused while the artifact is trashed, and limited
  to 300 batches per artifact and viewer every five minutes.
- **Trash.** Trashing an artifact keeps its database, as a form's is kept;
  access through the artifact ends. The trash dialog says so.
- **Routines feed it.** The owner's routines reach it as any database they
  own: `artifact.database()` in the SDK, or a routine knob of kind
  `database`. Data from a connected app reaches a page that way: a routine
  writes it into the artifact's database, and the page reads it.

## API

Mounted at `/artifacts` on DSS (utoipa tag `artifacts`, camelCase JSON). Each
route on one artifact loads the document, answers 404 for anything that is not
an artifact, and takes the receipt from the document access extractor. The
public link's routes take no credential.

| Route | Access | Does |
| --- | --- | --- |
| `POST /artifacts` | edit on `projectId` when given | Create the document, link sharing off, with version 1. 201. |
| `GET /artifacts/{id}` | view | The artifact and its served version. |
| `GET /artifacts/{id}/versions` | view | History, newest first, with file counts and sizes. |
| `POST /artifacts/{id}/versions` | edit | Save a new version from `baseVersion`. 201, 409 when stale. |
| `GET /artifacts/{id}/versions/{n}` | view | One version's file table. |
| `GET /artifacts/{id}/versions/{n}/files` | view | Every file of a version, base64, so an agent can read back the source it will change. |
| `POST /artifacts/{id}/versions/{n}/restore` | edit | Save version `n` again as the newest. 201, 409 when stale. |
| `POST /artifacts/{id}/view` | view, signed in, not a visitor | The frame URL and a content token for one version (current by default) and scene. 403 for someone who opens it only as a visitor on its public link. |
| `POST /artifacts/{id}/database/ops` | comment ("Can use") | Row changes to its own database; the database op batch's body and answers. |
| `POST /artifacts/{id}/visitor-preview` | owner | "View as visitor": what the public link serves, on or not. |
| `POST /artifacts/{id}/public` | none | The visitor's view, while the link serves. Limited per artifact and address. |
| `POST /artifacts/{id}/reports` | none | "Report this page", while the link serves. 204. Limited per artifact and address. |
| `GET /artifacts/team-settings` | team member | The team's switch for public links. |
| `PUT /artifacts/team-settings` | team admin | Turn public links on or off. |
| `GET /artifacts/reports` | team admin | Open reports of pages the team's members own. |
| `POST /artifacts/reports/{id}/review` | team admin | `take_down` (turn the link off) or `dismiss`; closes the reports. 204. |

Bodies are limited to 32 MiB of inline base64. File contents are only ever
returned as JSON on the API origin, never as a page: a Macro origin never
serves an artifact's HTML.

## Serving: one origin per artifact, one frame origin

Pages run code their viewers did not write, so they never run on a Macro
origin. The content domain is typed as `ArtifactContentUrl`:

| Environment | Content host |
| --- | --- |
| local | `artifacts.localhost:8086` (browsers resolve `*.localhost` to loopback) |
| dev | `artifacts.dev.macro-agent-gateway.com` |
| prod | `artifacts.macro-agent-gateway.com` |

It reuses the preview gateway's zone, already a registrable domain outside
macro.com with its own certificates, because a new domain needs registration
outside the repository. Artifact pages are therefore same-site with agent
previews; neither holds a credential the other could use. Moving to a
dedicated registrable domain before public links is a change to this URL and
the preview gateway stack.

Two kinds of host, both answered by DSS (`inbound/content_router.rs`):

- `<document id>.<content host>`: the artifact's page. One origin per artifact
  keeps storage, service workers and cookies apart between artifacts and
  stable across versions. Paths are `/t/<token>/<path>` (an empty path or a
  directory is `index.html`) and `/__macro/runtime/<n>.js`.
- `frame.<content host>/<document id>`: Macro's frame document, the same for
  every artifact, which holds the page. Its script is
  `/__macro/frame/1.js`.

DSS sends every request whose host is the content host or under it, on any
port, to the content router before CORS, authentication or any other routing
(`serve_artifact_content_by_host` in `src/api.rs`): no API route answers on a
content host and the content router answers on no other. The gateway forwards
`*.artifacts.<preview domain>` to DSS at listener priority 7, ahead of every
path rule; the preview gateway stack owns the certificate and DNS.

Only `GET` and `HEAD` are served. A page or the frame document requested
top-level (`Sec-Fetch-Dest: document`) is refused, so an artifact never shows
at its own address posing as anything. A file's hash is its ETag (HTML adds
the runtime it was served with); token URLs are cached `immutable`.

### What a page may reach

Every page response carries (`domain/policy.rs`):

```text
Content-Security-Policy: default-src 'self'; script-src 'self' 'unsafe-inline' 'unsafe-eval' blob:;
  style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:;
  media-src 'self' data: blob:; connect-src 'self'; worker-src 'self' blob:; frame-src 'none';
  object-src 'none'; manifest-src 'none'; base-uri 'none'; form-action 'none';
  frame-ancestors https://frame.<content host>; sandbox allow-scripts allow-same-origin
Permissions-Policy: camera=(), microphone=(), geolocation=(), … (every powerful feature off)
X-Content-Type-Options: nosniff
Referrer-Policy: no-referrer
X-DNS-Prefetch-Control: off
Cross-Origin-Resource-Policy: same-origin
```

- The page loads and fetches only its own origin, which serves only its own
  files. No CDN is allowed: a page ships its libraries as files.
- It submits no form anywhere (`form-action 'none'`, and no `allow-forms`).
- Only the frame document may embed it (`frame-ancestors`), and the response
  sandboxes it the same way the frame does, even if loaded some other way.

### The frame

The web app embeds the frame document, which embeds the page:

```text
Macro app ──iframe──▶ frame.<content host>/<id>  ──iframe──▶ <id>.<content host>/t/<token>/index.html
  (block-artifact)      Macro's code; CSP frame-src            the page: sandbox allow-scripts
                        <id>.<content host> only;              allow-same-origin
                        frame-ancestors: Macro app origins
```

- **No popups, forms, downloads, modals or top navigation.** The page's
  iframe sandbox is `allow-scripts allow-same-origin` and nothing else, so
  `window.open`, `target=_blank`, form submission, downloads, `alert` and
  navigating the top window or its parent all fail. The app's iframe around
  the frame document carries the same sandbox.
- **No navigating itself away.** A sandbox does not stop a frame from
  navigating itself, and a page could carry data out in the URL. An
  embedder's `frame-src` governs every navigation of the frames it embeds,
  including ones the frame starts itself, so the frame document's `frame-src`,
  naming only this artifact's origin, stops the page before the request is
  made. The page cannot script the frame document to get around it: they are
  different origins. The Macro app itself has no Content-Security-Policy, so
  the frame document is the only place this rule can live.
- `allow-same-origin` is safe because the origin is the artifact's own: the
  page keeps `localStorage` and the like, shared only with other versions of
  itself.
- The page URL, with its token, reaches the frame document in its fragment,
  which no server or log sees; the frame drops it from its own URL once read.

Gaps: WebRTC can reach other hosts (no browser lets a Content-Security-Policy
stop it), and a page can navigate itself within its own origin, which reaches
only its own files on Macro's server. Both are open questions in the design.

### The content token

`POST /artifacts/{id}/view` runs the normal document access check, then
issues a token (`domain/token.rs`) that:

- names one artifact and one version, and the URL path carries no version: the
  token decides which version's files a request gets, so it opens no other;
- names the viewer by a keyed hash of their user id, never the id: the page can
  read its own URL, so its author learns nothing about who is looking. Spans
  record the hash;
- lasts five minutes. The frame asks for a new one before it expires, through
  the same access check, so a person removed from an artifact loses its files
  within one lifetime;
- is HS256 with DSS's document permission secret under its own audience
  (`artifact-content`) and issuer (`artifacts`). Every document permission
  decoder refuses a token with an audience, and this decoder requires one, so
  neither can stand in for the other. A key of its own needs a new Doppler
  value; until then the separation is by audience, issuer and claims.

The token rides in the page's path so every relative URL the page resolves
carries it, with no cookie (third-party frames get none). To renew it in
place, the frame posts the new token to the page, and the runtime stub
rewrites the document's own URL with `history.replaceState`: everything the
page resolves after that carries the new token, with no reload. Absolute
paths (`/app.js`) and URLs a stylesheet resolved before the renewal keep the
old token, so pages use relative URLs; the manifest's path rules make every
file reachable that way.

`POST /view` needs a signed-in viewer. A visitor's token comes from the
public link (see [Public links](#public-links)).

## The runtime

The serving edge puts `<script src="/__macro/runtime/<n>.js">` ahead of every
script in each HTML file: after `<head>` when there is one, otherwise after the
doctype. Contract 1 (`domain/assets/runtime-1.js`) defines a frozen
`window.macro` with `runtime`, `theme` and `onThemeChange`, applies the theme
(`data-macro-theme`, `color-scheme`), renews the token, and tells its parent
it is ready. The bridge that lets a page make SDK calls through the frame
extends this contract in a later phase.

Messages, all checked by source window and origin:

| From → to | Message | Meaning |
| --- | --- | --- |
| page → frame | `{type: 'macro:ready', runtime}` | The stub loaded. |
| frame → app | `{type: 'macro:frame:page', message}` | Any message from the page, for the app to validate. |
| app → frame | `{type: 'macro:frame:token', token}` | A renewed token. |
| app → frame | `{type: 'macro:frame:theme', theme}` | Light or dark. |
| frame → page | `{type: 'macro:token' \| 'macro:theme', …}` | The same, relayed. |

The frame learns the app's origin from the app's first message; only Macro's
app origins may embed it.

## Sharing

The document permission model, with three differences:

- **Link sharing starts off.** `create_artifact` sets
  `InitialLinkShare::Exact(LinkShareState::Off)`, never the team's default.
- **A link grants View at most.** Editing a document's sharing
  (`edit_document`, the one path every share route and mutation takes)
  refuses an artifact link above View, and refuses "anyone with the link"
  unless the owner's team allows public artifact links
  (`team_artifact_settings`, read with `owner_team`). Comment ("Can use") and
  Edit go to named people, teams and channels.
- **"Can use".** The share UI shows the stored Comment level as "Can use" on
  an artifact; documents are unchanged.

Posting an artifact in a channel grants the channel the poster's own level,
capped at Comment, as a PDF does (`grant_level` in
`crates/channels/src/domain/reference_sharing.rs`); nobody passes on Edit by
posting. An artifact that shares data, one with a live shared read, is
passed on only by its owner's post (`has_live_shared_read` in the channel
adapter reads `artifact_grants` rows with `revoked_at IS NULL`).

Mentioning someone in a link-shared document's comments normally writes them
a user grant at the link's level. An artifact gets none
(`crates/messages/src/domain/delivery.rs`,
`macro_db_client::share_on_mention`): a person's own grant would also open
the artifact's database, which a link never does.

An artifact an agent creates while answering a channel message is shared with
that channel like any item it creates: creation goes through the documents
domain, which records the `document.created` activity as the bot acting for
the person who asked, which is what the channel share looks for.

## Shared reads

The one addition to the permissions model: the artifact's recorded owner
shares the answer of a saved query with everyone who can open the artifact,
whether or not they can open its database. Code: `domain/shared_reads/`,
`outbound/pg_shared_reads.rs`, `inbound/shared_reads_router.rs`,
`inbound/database_events.rs`; DSS's `outbound/artifact_shared_reads.rs`
adapts the databases SQL service, entity access and the notification ingress.

```text
artifact_grants                      one approval; revoked rows stay as the audit trail
  id, document_id → "Document" ON DELETE CASCADE, name, kind ('shared_read')
  target_id (saved query), database_id (the one database it reads)
  config {"frozen"}, approved_by, team_id, approved_at, revoked_at, revoked_reason
  UNIQUE (document_id, name) WHERE revoked_at IS NULL; INDEX (document_id);
  INDEX (database_id) WHERE revoked_at IS NULL
artifact_shared_results              the stored answer, the only thing served
  grant_id → artifact_grants ON DELETE CASCADE, result, row_count,
  refreshed_at, refresh_due_at, claimed_until (a refresher's lease)
```

- **Waiting.** A declared read with no live grant waits and shows nothing. A
  read whose declared query differs from the granted one is "changed": the
  granted query keeps serving until the owner approves the change. A live
  grant the current version no longer declares keeps serving until revoked.
  When an editor, or any agent, adds or changes a read, the owner gets an
  `artifact_shared_read_waiting` inbox notification.
- **Approval.** Only the recorded owner, a person signed in to the app (never
  a bot, a program, a team, or a folder's owner), with Owner on the query's
  database, approves, and only the query the current version declares
  (`savedQueryId` in the request; another is a 409). The saved query runs with
  `DatabasesSql::run_saved_query` as the owner: a catalog of its one
  database, capped at view. Saved queries take no parameters, so nothing a
  page or an embed sets reaches the query. Frozen stores the answer once;
  kept up to date re-runs it. Approving again replaces the live grant
  (`replaced`).
- **Exposure.** The preview counts, of the people the artifact is shared with
  now, those who cannot open the database (`get_users_by_entity` on both):
  advice for the dialog, not a limit.
- **Serving.** `GET /artifacts/{id}/shared/{name}` answers
  `{ result, sharedBy: { name }, refreshedAt, frozen }` from the stored
  answer, never by running a query; 409 `waiting_for_approval` (with the
  owner's name) or 404 `not_shared` otherwise. `SharedReadReader` takes a
  viewer's receipt or a `PublicVisitor` that only the public route builds
  after verifying its anonymous token; `served_read_response` gives both the
  same contract.
- **Refresh.** A kept-up-to-date read is due hourly (`REFRESH_INTERVAL`),
  now when the owner asks, and now when its database changes: the
  `artifact-shared-reads` consumer of `macro.databases` marks reads of a
  database whose tables changed due, and revokes reads of a purged one.
  Each event is one indexed update; a failure is retried, then logged and
  committed, so one bad event never stalls a partition, and each is handled
  under a span parented on the producer's trace. A refresher in every DSS
  replica takes due reads every 30 s under a lease (`FOR UPDATE SKIP
  LOCKED`) and re-runs each as its approver. A read stops (`access_lost`)
  when the approver can no longer read the query or view its database, and
  (`left_team`) when they left the team they were on at approval; a frozen
  read is checked on the same schedule but never re-run.

| Route | Access | Does |
| --- | --- | --- |
| `GET /artifacts/{id}/shared` | view | Every read declared or served, its state, the owner and how many people see it. |
| `GET /artifacts/{id}/shared/{name}` | view (or a verified visitor) | The stored answer. |
| `POST /artifacts/{id}/public/shared/{name}` | a visitor token for this artifact, in the body | The stored answer, for a visitor on the public link. |
| `GET /artifacts/{id}/shared/{name}/preview` | recorded owner | The declared query's answer today and who gains it. |
| `POST /artifacts/{id}/shared/{name}/approve` | recorded owner, in person | Share it, frozen or kept up to date. |
| `POST /artifacts/{id}/shared/{name}/revoke` | recorded owner, in person | Stop sharing it. |
| `POST /artifacts/{id}/shared/{name}/refresh` | recorded owner, in person | Re-run it now. |
| `GET /artifacts/databases/{id}/exposing` | view on the database | The artifacts sharing reads of it, for its share dialog. |

The web app shows them in the share dialog's Access card (a tab on phones),
a bar under the header for the owner with a count on Share, and the
database's share dialog. Channel sharing reads `artifact_grants` rows with
`revoked_at IS NULL` to keep an artifact that shares data passed on by its
owner alone.

## Public links

Off until a team admin turns on "Allow public artifact links" (Settings →
Team → General, `team_artifact_settings.public_links_enabled`). Then the owner
can set the link to "Anyone with the link", at View; the share dialog asks
first, says what a visitor sees and offers "View as visitor".

- **Who gets which view** (`ArtifactsApi::audience`, `service/public.rs`).
  Signed out is always a visitor. A signed-in person gets their own view, at
  their level, when they are in the owner's team (`owner_team`, the
  organization), hold a grant of their own (by name, channel, team or folder:
  the document's `get_users_by_entity` audience, which never counts the link),
  or hold more than View (a link grants View at most), or when the link is
  not public. Everyone else, here only by the public link, is a visitor.
  `POST /view` refuses a visitor with 403, and whatever issues a person a
  view or a credential asks `audience` first.
- **The public page** (`/app/artifact/<id>/public` in the web app, with no
  app chrome) asks a signed-in person's own view first and opens the artifact
  itself when it is given; otherwise it asks `POST /artifacts/{id}/public` and
  shows the visitor's view. Nothing on it runs as the person looking: the
  frame serves a visitor only shared reads.
- **A visitor's shared reads.** `POST /artifacts/{id}/public/shared/{name}`
  with body `{ "token": "<visitor content token>" }`: the token
  `POST /public` (or "View as visitor") issued for this artifact, sent in the
  body so it never reaches a URL or a log. The route checks it is a live
  visitor token for this artifact (`ContentTokens::verify_visitor`; a
  person's token is refused), builds a `PublicVisitor` and answers through
  `served_read_response`, so the body and refusals are those of
  `GET /artifacts/{id}/shared/{name}`.
- **Frozen on a public link.** A shared read is frozen or kept up to date by
  its approval, the same for every reader; nothing freezes it because the
  link is public. The public-link confirmation lists each approved read and
  whether it is frozen, so the owner can freeze one in the Access tab first.
- **The visitor's token** is a content token whose viewer is `visitor`, not a
  person's keyed hash. It names the current version only, lasts five minutes,
  and carries no credential, so a visitor gets the page's files and nothing
  else. Old versions are never served to a visitor.
- **It serves while** the artifact is out of the trash, its link is public and
  the owner's team allows public links. Turning any of those off refuses new
  tokens at once; one already issued lapses within its lifetime.
- **Reports** (`artifact_reports`) wait in the owner's team admins' queue
  (`GET /artifacts/reports`); taking a page down turns its link off through
  the documents domain, as the share dialog would. The owner can turn the
  link off in the share dialog.

## Agent surface

`macro.artifacts` in the SDK (`packages/sdk/src/entities/artifacts`), which
code-mode agents and SDK users share: `create`, `byId`, and on an `Artifact`
(a `Document`) `current`, `versions`, `pageVersion`, `files` (read back),
`publish`, `restoreVersion` and `database()`. `publish` sends every file of
the new version, and `database: true` (or a `Database` the owner owns) for a
page that keeps data; it is refused when someone saved after its base
version. The namespace's `@agent` guidance tells agents what a page cannot do
(no network, CDN, forms or popups; relative URLs), never to write workspace
data into a page's files, and to bring a connected app's data in through a
routine that writes the artifact's database. `POST /view`, the database ops
route and the public link's routes are the web app's and are skipped there. There is no AI tool for
the channel bot yet: an agent in a channel publishes through code mode.

## Traces

`artifact.create`, `artifact.publish`, `artifact.restore`, `artifact.get`,
`artifact.versions`, `artifact.version`, `artifact.files`, `artifact.view`
(document id, version, scene), `artifact.database_rows` (document and
database id, op count), `artifact.visitor_view`, `artifact.visitor_preview`,
`artifact.report`, `artifact.team_settings`, `artifact.update_team_settings`,
`artifact.open_reports`, `artifact.review_reports` and, for each content
request,
`artifact.content_request` (host kind, status) around `artifact.content`
(document id, version, path, viewer hash). Tokens are never recorded.
Shared reads: `artifact.shared_read.{overview,preview,approve,revoke,refresh_now,serve,exposing}`
(document id, name, grant id, row count; never rows), `artifact.shared_read.refresh`
per grant (outcome, row count), `artifact.shared_read.refresh_round` per
refresher round, `kafka.process` → `artifact.shared_read.database_changed` /
`database_deleted` per database event, and `artifact.shared_read.version_saved`.

## Infrastructure

- `infra/stacks/preview-gateway`: the `*.artifacts.<preview domain>`
  certificate and DNS, pointed at the shared gateway ALB.
- `infra/stacks/cloud-storage-service`: that certificate on the gateway
  listener and the host rule forwarding it to DSS.
