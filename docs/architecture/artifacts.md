# Artifacts

An artifact is an HTML page an agent writes and saves as a Macro document.
This page covers what is built: the document type, versions, where files
live, how a page is served and framed, the content token, the runtime that
lets a page call the SDK as its viewer, consent, embeds, rail pins, sharing,
the agent surface, an artifact's own database, shared reads, public links,
refreshes from a routine, remix, the team gallery and presenting.
The product design and the phases still to come are in
[the artifacts platform design](../design/artifacts-platform.md); this is
phases 2 (static artifacts), 3 (the runtime), 4 (its own database), 5
(shared reads), 6 (refresh from a routine) and 7 (public links), and of
phase 8 the gallery and remix. Code: `crates/artifacts`, hosted by
`services/document_storage_service`, and `apps/web/src/features/block-artifact`.

Everything here is behind the `enable-artifacts` flag: the web app hides the
block and its creation, and the backend refuses to create, save or restore
for a person without it. Local stacks skip the flag on both sides: the web
app turns it on in local builds and the backend treats everyone as enabled.
Reading and viewing an artifact someone shared stay open; a flag is never an
access check.

## An artifact is a document

An artifact is a `Document` with file type `artifact` (mime
`application/x-macro-artifact`, file association `Artifact`, route
`/app/artifact/<id>`). Sharing, Drive, Recent, search by name, comments and
mentions are the document ones. There is no artifact entity type. The
`artifacts` table holds only what a document does not, one row per artifact,
written when it is created: `database_id` (its own database), the remix
origin (`remixed_from_document_id`, `remixed_from_version`) and the gallery
listing (`gallery`, `gallery_team_id`, `gallery_team_share`).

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
  runtime   the runtime contract the page was written for ("1", "2")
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
  until the owner approves it (see [Shared reads](#shared-reads)). So are
  refreshes: `"refresh": {"feed": {"routine": "<id>", "gapSeconds": 300}}`
  (at most 10, a gap of 60 to 86,400 seconds, names not repeating a shared
  read's), which run nothing until the owner approves them (see
  [Refresh from a routine](#refresh-from-a-routine)).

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
base version it already loaded. Preview images sit beside them, at
`artifacts/<document_id>/previews/<version>.webp`. Permanent deletion goes
through the delete document worker: version rows cascade with the `Document`
row, and the worker deletes the whole prefix.

## Its own database

An artifact that keeps data gets a normal Macro database, owned by the
artifact's owner, who opens it like any other. `artifacts.database_id` names
it (UNIQUE: one artifact per database).

- **Out of Drive.** `GET /databases` marks it `kept_by_artifact`, and Drive's
  lists (My Files, Shared with me, folders) and its sidebar's Databases leave
  it out, as they do a poll's: Drive lists the artifact, and its share
  dialog's Access tab opens the database (Open its database). Search, Cmd+K,
  links and the database pickers outside Drive still find it.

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
  writes it into the artifact's database, and the page reads it, and can ask
  the routine to run now (see [Refresh from a routine](#refresh-from-a-routine)).
- **One card in chat.** The artifact stands for its database and the
  routines that feed or refresh it, as a form stands for its database: an
  agent presents the artifact's card alone (the SDK's `@agent` guide and
  ExecuteCode's PresentView description say so), and the card is the page
  itself, with when its routines last ran (see [In chat](#in-chat)). The
  web's cards widget leaves out a database or routine
  card the artifact's card in the same widget stands for: its own database
  (`GET /artifacts/{id}`'s `databaseId`), a refresh's routine
  (`GET /artifacts/{id}/refresh`), or a routine whose knobs, code or
  instructions name the artifact or its database. Only chat changes: the
  database stays in Drive, the sidebar and search, the routine in Routines,
  and both open from the artifact's side panel (**Open database**, the
  owner's **Open routine**) and by id.

## API

Mounted at `/artifacts` on DSS (utoipa tag `artifacts`, camelCase JSON). Each
route on one artifact loads the document, answers 404 for anything that is not
an artifact, and takes the receipt from the document access extractor. The
public link's routes take no credential.

| Route | Access | Does |
| --- | --- | --- |
| `POST /artifacts` | edit on `projectId` when given | Create the document, link sharing off, with version 1, shared at Can use with the channel its agent session was started in (none for a private chat with one's own agent or a call outside a session; a failed share leaves it private). 201. |
| `GET /artifacts/{id}` | view, not a visitor | The artifact and its served version. |
| `GET /artifacts/{id}/versions` | view, not a visitor | History, newest first, with file counts and sizes. |
| `POST /artifacts/{id}/versions` | edit | Save a new version from `baseVersion`. 201, 409 when stale. |
| `GET /artifacts/{id}/versions/{n}` | view, not a visitor | One version's file table. |
| `GET /artifacts/{id}/versions/{n}/files` | view, not a visitor | Every file of a version, base64, so an agent can read back the source it will change. |
| `POST /artifacts/{id}/versions/{n}/restore` | edit | Save version `n` again as the newest. 201, 409 when stale. |
| `POST /artifacts/{id}/view` | view, signed in, not a visitor | The frame URL and a content token for one version (current by default) and scene. 403 `link_only` for someone who opens it only as a visitor on its public link. |
| `POST /artifacts/{id}/database/ops` | comment ("Can use") | Row changes to its own database; the database op batch's body and answers. |
| `POST /artifacts/{id}/visitor-preview` | owner | "View as visitor": what the public link serves, on or not. |
| `POST /artifacts/{id}/public` | none | The visitor's view, while the link serves. Limited per artifact and address. |
| `POST /artifacts/{id}/reports` | none | "Report this page", while the link serves. 204. Limited per artifact and address. |
| `GET /artifacts/team-settings` | team member | The team's switch for public links. |
| `PUT /artifacts/team-settings` | team admin | Turn public links on or off. |
| `GET /artifacts/reports` | team admin | Open reports of pages the team's members own. |
| `POST /artifacts/reports/{id}/review` | team admin | `take_down` (turn the link off) or `dismiss`; closes the reports. 204. |
| `POST /artifacts/{id}/credential` | view, a person in the app | The page credential: a five-minute token for the frame, its scope, the viewer's level and consent. 429 past the limit. |
| `GET`, `POST`, `DELETE /artifacts/{id}/consent` | view, a person in the app | Read, grant (keeping a live one) or withdraw the viewer's consent. |
| `GET /artifacts/pins` | a person in the app | The caller's rail pins to artifacts they can still open, oldest first. |
| `PUT`, `DELETE /artifacts/{id}/pin` | view to pin; none to unpin | Pin to or remove from the caller's rail; at most 12, 409 past it. |
| `GET /artifacts/home-widgets` | a person in the app | The caller's Home widgets of artifacts they can still open, in order, with their settings. |
| `PUT /artifacts/{id}/home-widget` | view, a person in the app | Add it last on the caller's Home with a scene, props and height; at most 6, 409 past it; adding one already there changes nothing. 204. |
| `PATCH /artifacts/{id}/home-widget` | a person in the app | Replace the settings of the caller's widget; 404 when there is none, so a late save never adds one back. 204. |
| `DELETE /artifacts/{id}/home-widget` | a person in the app | Remove it from the caller's Home. 204. |
| `PUT /artifacts/home-widgets/order` | a person in the app | Put the caller's widgets in the order given; any not named follow. 204. |
| `POST /artifacts/{id}/remix` | view, not a visitor | A new artifact the caller owns from the current version; see [Remix](#remix). 201. |
| `GET /artifacts/{id}/preview` | view, not a visitor | The newest stored picture of its page, `image/webp`; 404 before the first render. See [Previews](#previews). |
| `GET /artifacts/gallery` | signed in | The team's gallery: listed artifacts the caller can open, newest saved first; empty for someone on no team. |
| `GET`, `PUT /artifacts/{id}/gallery` | recorded owner, a person in the app | Read or set whether it is listed; see [Team gallery](#team-gallery). |

A person's level for the page comes from a grant to them, a channel or a
team. When only the artifact's link lets a signed-in person in, a member of
the owner's organization (the owner's team, as `owner_team` finds it) gets
"Can view", an `artifact_view` credential and the usual consent prompt, and
never "Can use"; anyone else is refused (403 `LinkOnly`), and the frame falls
back to the visitor's view: shared reads only. A link never raises a grant's
level. Consent follows the same rule. It is one function,
`runtime_service::page_level`, which `POST /view` and the public page reach
through `ArtifactsApi::audience` too.

The runtime routes (`inbound/runtime_router.rs`, merged into the same
`/artifacts` router) take `AccountHolderOrInternal`, need a directly signed-in
caller and refuse any program (`is_program_run`): a scoped credential, an
account manager's, a bot, an internal caller, an agent run or code mode. So a
page can never get a credential, grant itself consent or pin itself; the
frame also refuses those paths before sending. Nothing but the person adds a
widget to their own Home.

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
  directory is `index.html`), `/__macro/runtime/<n>.js`, and Macro's
  stylesheet `/__macro/styles/<n>.css` with its fonts under
  `/__macro/fonts/` (see [Macro's look](#macros-look)).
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
  frame-ancestors https://frame.<content host> <Macro app origins>; sandbox allow-scripts allow-same-origin
Permissions-Policy: camera=(), microphone=(), geolocation=(), … (every powerful feature off)
X-Content-Type-Options: nosniff
Referrer-Policy: no-referrer
X-DNS-Prefetch-Control: off
Cross-Origin-Resource-Policy: same-origin
```

- The page loads and fetches only its own origin, which serves only its own
  files. No CDN is allowed: a page ships its libraries as files.
- It submits no form anywhere (`form-action 'none'`, and no `allow-forms`).
- Only the frame document, inside the Macro app, may embed it
  (`frame-ancestors` names both: browsers check every ancestor), and the response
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
- When the app asks (`macro:frame:focus`), the frame document focuses the
  page, so the app can hand the page the person's keys (see
  [Presenting](#presenting)); otherwise it leaves focus alone.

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
doctype. A version pins its contract; a save that names none gets the current
one, 2.

- **Contract 1** (`domain/assets/runtime-1.js`) defines a frozen
  `window.macro` with `runtime`, `theme` and `onThemeChange`, applies the
  theme (`data-macro-theme`, `color-scheme`) and the viewer's theme tokens,
  renews the token, and tells its
  parent it is ready.
- **Contract 2** is the public SDK, bundled for a browser by the code-mode
  generator (`packages/code-mode-sdk/src/artifact-runtime.ts`, built into
  `code_mode_assets::ARTIFACT_RUNTIME` as a classic script so it runs before
  the page's own). It keeps contract 1's members and the token renewal.

### Runtime 2: what a page gets

`window.macro` is an SDK client (`macro.tasks`, `macro.documents`,
`macro.databases`, …) whose every request goes through a `fetch` that posts it
to the frame; the client's hosts are placeholders
(`https://<service>.sdk.invalid`) that resolve nowhere. Beside the SDK:

| Member | What it is |
| --- | --- |
| `ready` | Resolves when the frame has said who is looking; requests wait for it. |
| `viewer` / `onViewerChange` | `{signedIn, level, canChange, consented}`; `level` is `view`, `use`, `edit` or `owner`, so a page can show controls as unavailable. |
| `props` / `onPropsChange` | The properties the embedding host set. |
| `presenting` / `onPresentingChange` | Whether the person is presenting the page full screen (see [Presenting](#presenting)). |
| `shared(name)` | A shared read: `{result, sharedBy: {name}, refreshedAt, frozen}`. |
| `refresh(name)` | Asks the routine the owner approved under `name` to run now, and resolves once the run ends: `{outcome: fresh \| started \| running, lastRunAt, finished}`. |
| `openUrl(url)` | Opens an `http(s)` link after Macro's dialog shows where it goes. |
| `requestAccess({type, id})` | Starts the existing access request for an item, after Macro's dialog. Needs a gesture. |
| `refusal(error)` | The typed refusal behind an error: `{code, message, entity?}`. |

The page also reports its content height (`macro:size`) for embeds.

Refusals are typed. An SDK call the frame refuses comes back as an HTTP error
whose body carries `refusal`, so the SDK raises its usual `MacroApiError`;
`shared`, `openUrl` and `requestAccess` reject with an `ArtifactRuntimeError`.
Codes: `consent_required`, `gesture_required`, `read_only`, `no_access` (a 403
on an item; `entity` names it for Request access), `rate_limited`,
`not_allowed`, `sign_in_required`, `waiting_for_approval`, `not_shared`,
`cancelled`, `unavailable`.

### Macro's look

A page can look like the app and follow the viewer's theme without copying
styles:

- **Theme tokens.** The app reads the viewer's resolved tokens where the frame
  sits (`FRAME_THEME_TOKENS` in `apps/web/src/features/theme/utils/frame-theme.ts`:
  `--color-*` surfaces, ink, edges, accent, status, priority and palette colors, plus
  `--font-sans` and `--font-mono`) and sends them with the light or dark theme
  (`macro:frame:theme`), again when the app's theme settles after a change
  and when the page says it is ready. Every runtime writes them as one
  `:root{…}` rule in the `macro-tokens` cascade layer, in a
  `<style data-macro-tokens>` first in `<head>` that declares Macro's layer
  order (`macro-defaults`, `macro-tokens`, `macro`) before anything the page
  declares. Every rule the page writes itself, layered or not, whatever its
  specificity, ranks above all three. Names must be `--` slugs, and a value
  with `<`, `>`, `{`, `}`, `;` or `\` is dropped. The token names are a contract with stored pages:
  add, never rename.
- **The stylesheet.** `/__macro/styles/1.css` (`domain/assets/styles-1.css`),
  served on every artifact's origin outside any token, styles plain elements
  and a set of classes mirroring Macro's controls (bar, cards, rows, buttons,
  tabs, chips, badges, tables, metrics, bar lists, empty states, chart
  helpers); the SDK's `artifacts` TSDoc lists them for agents, with the rules
  that keep a page looking like the app (no title of its own, one level of
  surface, color that means one thing) and a worked example. Color classes
  carry meaning: `series-1` … `series-8` set `--series`, which dots, progress
  fills, `badge tone` and chart marks read (the accent without one), and
  `status-*`, `priority-*` and `success`/`warning`/`failure` color text and
  win over a series an ancestor set. `bars` rows share one grid (`subgrid`),
  so every bar spans the same track and values line up. A page opts in with a `<link>` to
  it. Its fallback tokens for light and dark (`data-macro-theme`) and its own
  scale variables are in `macro-defaults`, below the viewer's tokens, and its
  classes in `macro`, so the page's own styles override any of them. It
  sets no viewport height, since an embed fits the height of `<html>`. It names
  Inter (`/__macro/fonts/inter-latin-1.woff2`, the Latin subset the app uses).
  A file only gains classes and tokens; a change that would break a page that
  links it is a new file (`2.css`), so a page keeps the look it linked.

The design came from the HTML code-mode preview's `macro:styles`, which the
host inlines into the page; here the artifact's own origin serves it, the
policy needs no change (`style-src 'self'`, `font-src 'self'`), and the version
in its URL pins it.

### The frame's checks

The frame document relays page messages to the app and the app's answers back
(`macro:frame:relay`). The app's bridge (`block-artifact/bridge/`) performs
each request, with every routing rule in one place, `bridge/routing.ts`:

- **Hosts.** Only a placeholder host naming an SDK service the app has a host
  for is sent, to that host (`SERVER_HOSTS`); any other host, port, scheme or
  user info is refused. `unfurl` (which fetches any URL, so it could carry
  what the page read out) and the websocket gateway are refused, and so are
  the runtime's own routes (credential, consent, pins, view).
- **Credential.** The app asks `POST /artifacts/{id}/credential`, shares one
  credential per artifact among every surface that shows it, renews it once
  60% of its life has passed and once after a 401, and attaches it as a bearer
  token. Requests go with `credentials: 'omit'` (no session cookie),
  `redirect: 'error'`, and only `accept`, `content-type`, `if-match` and
  `if-none-match` from the page; answers pass on only their content type,
  ETag, Last-Modified and Retry-After. The page never sees the credential.
  Every SDK host enforces its scope: `artifact_view` holds a Can view page to
  reads, POST reads (`bridge/post-reads.json`, held to `POST_READS` by a test
  in `domain/assets/test.rs`) and read-only SQL.
- **Gestures.** A change needs a gesture. User activation reaches every
  ancestor frame and no cross-origin descendant, so the frame document is
  active exactly when the person just clicked or typed in the page; it stamps
  each relayed message with `navigator.userActivation.isActive`, which the
  page cannot set. A browser without the API gets no writes.
- **Rate.** Two token buckets per artifact in the app, shared by its
  surfaces: reads 120 at once and 10 a second, writes 20 at once and 2 a
  second. On the server, `crates/rate_limit` limits credentials per artifact
  and viewer at the credential route (a Redis token bucket: 30 at once, one
  more every 10 seconds). The server does not count the calls one credential
  makes; that would need a check in every SDK host.
- **Consent.** Before the first request other than an own-database or shared
  read; see [Consent](#consent).
- **Own database.** A request under `/databases/<declares.database>` needs no
  consent. A "Can use" viewer's `POST /databases/<id>/ops` goes to
  `POST /artifacts/{id}/database/ops`, which takes the same batch; Edit and
  Owner reach the database itself.
- **Visitors.** A surface marked `visitor` (a signed-out public link) gets no
  credential: shared reads are sent without one, and every other request
  answers `sign_in_required`. So does a signed-in person whose credential is
  refused because only the link lets them in from outside the owner's
  organization (`session.linkOnly`).

Shared reads go to `GET /artifacts/{id}/shared/{name}` (see
[Shared reads](#shared-reads)); its 409 `waiting_for_approval` and 404
`not_shared` reach the page as those refusals. A refresh (`macro:refresh`)
goes to `POST /artifacts/{id}/refresh/{name}` with the credential and no
consent or gesture, since nothing acts as the viewer; while a run is in
progress the frame asks `GET` every 2 seconds, for up to 3 minutes. A
visitor gets `sign_in_required`, and a raw SDK request to any
`/artifacts/{id}/refresh` route is refused as a control route. `POST
/artifacts/{id}/database/ops` belongs to the artifact's own database phase;
until it lands, a "Can use" viewer's own-database ops get its 404.

### Consent

`artifact_viewer_consents (document_id, user_id, granted_at, revoked_at)`
holds one live row per person and artifact (a partial unique index).
Withdrawing sets `revoked_at` and keeps the row, and a new grant adds one, as
`agent_session_tool_standing_approval` keeps approvals. A consent covers the
versions of whoever published the one the person agreed to, and their own: a
version anyone else publishes or restores is code they never saw, so the live
consent stops counting (`live_consent` in `pg_runtime.rs`) and the page asks
again; the next grant closes the old row and adds one.

The credential response carries the viewer's live consent. When a page first
asks for workspace data without one, the artifact's own block opens Macro's
dialog at once, with the design's words ("This page can act as you in Macro.
…", Allow and Not now); an embed shows an overlay with Review instead, and the
request waits. Not now keeps own data and shared reads working and shows a
bar with Review; nothing asks again until the person reviews.

### Messages

All checked by source window and origin:

| From → to | Message | Meaning |
| --- | --- | --- |
| page → frame | `macro:ready` (`runtime`) | The runtime loaded. |
| page → frame | `macro:request`, `macro:shared`, `macro:openUrl`, `macro:requestAccess` (`id`, …) | Runtime 2's asks. |
| page → frame | `macro:size` (`height`) | The page's content height. |
| frame → app | `macro:frame:page` (`message`, `gesture`) | Any page message, with the frame's gesture stamp. |
| app → frame | `macro:frame:token`, `macro:frame:theme` (`theme`, `tokens`) | A renewed token; light or dark, with the viewer's theme tokens. |
| app → frame | `macro:frame:relay` (`message`) | A message for the page, passed on unchanged. |
| app → frame | `macro:frame:focus` | The app focused the frame document; focus the page. |
| app → page | `macro:init` (`viewer`, `props`, `presenting`) | Who is looking, the props, and whether the page is presented; sent again on any change. |
| app → page | `macro:answer` (`id`, …) | An HTTP answer (`status`, `headers`, `body`), a `refusal`, a `shared` result or `done`. |

The frame learns the app's origin from the app's first message; only Macro's
app origins may embed it.

## Presenting

The person presents an artifact from its desktop header: **Present** (a
header button and a title menu row) takes the block's frame full screen,
with none of Macro's chrome; the browser's Esc leaves.

- **Only Macro enters it.** The app calls `requestFullscreen` on the element
  around its frame, from the person's click, so the browser requires and
  checks the gesture. Neither iframe allows full screen (`allow=""`, and
  the sandbox and Permissions-Policy are unchanged), so a page can never take
  the screen itself, and nothing about the page's rules changes.
- **What it shows.** The version and scene the block shows, as they are:
  there is no stepping between scenes. A page that runs its own slides reads
  `macro.presenting` (runtime 2, sent in `macro:init`) to fill the screen
  and hide its own controls. Runtime 1 pages are not told.
- **Keys.** Once full screen, the app focuses the frame and sends
  `macro:frame:focus`, and the frame document focuses the page, so the
  page's own arrow keys work at once.
- **Listeners.** `macro:init` is sent again when presenting changes, and
  runtime 2 calls `onViewerChange` and `onPropsChange` only when their own
  values changed, so a page keeps its place when presenting starts.
- **Dialogs.** Nothing outside the full-screen element shows, so Macro's
  dialogs for a page's asks (consent, `openUrl`, `requestAccess`) leave full
  screen before they open.
- **Where.** Desktop only, where the browser allows full screen
  (`document.fullscreenEnabled`); the touch header, the public page and
  embeds have no Present. Code: `primitives/create-artifact-presentation.ts`.

## Rail pins

`artifact_rail_pins (user_id, document_id, pinned_at)` is a table of its own:
Drive favorites and the older `Pin` table serve other things. Anyone who can
open an artifact pins it from its title menu. It shows on the desktop rail
under Macro's apps and, on a phone, as a row of the dock's More drawer, and
opens full screen in the focused split. The list shows only artifacts the
person can still open (one batch access query) and that are not in the trash;
a pin whose access ended stays stored and comes back with access.

## Home widgets

A person shows artifacts live on their own Home, as widgets
(`artifact_home_widgets (user_id, document_id, position, scene, props,
height, added_at)`, `HomeWidgets` in `runtime_ports.rs`, the runtime routes).
They are personal: every route is `person_in_app`, so a page, an agent or a
program never adds one for anyone, and nothing sets them for a team.

- **What one shows.** The settings a document embed keeps: an optional
  `scene`, `props` (name to string, number or boolean, checked for shape on
  the server, `WidgetSettings`) and the page's last measured height, so Home
  reserves the slot while the page loads. As for an embed, the app passes the
  page only the props the version it shows declares, of their type, and opens
  the main page when the version no longer has the scene.
- **Who sees which.** The list shows only artifacts the person can still open
  (one batch access query) and that are not in the trash, at most 6
  (`MAX_HOME_WIDGETS`); a widget whose access ended stays stored and comes
  back with access. At most 32 rows are kept per person, within what the list
  reads. Adding needs view on the artifact; changing settings, reordering and
  removing need none, since the widget is the person's own. A settings save
  never adds a widget back: it answers 404 once the widget is gone.
- **Adding.** Always the person's click: **Add to Home** in the artifact's
  title menu (with the scene the block shows), on its chat card and on the
  Artifacts page, and **Add widget** on desktop Home, which opens the
  `/artifact` picker. Each then asks for the props the version declares. One
  added from the team gallery that someone else owns is remixed first and the
  copy added, so their later edits never run on this person's Home as them;
  a widget of someone else's artifact offers **Remix to keep your own copy**,
  which swaps it for the person's own copy.
- **Desktop.** Under Home's composer, after Today and the priorities
  (`block-artifact/views/home-widgets.tsx`, from `HomeChatStart`): each
  widget in its own `HomeSectionBoundary`, a header with the name, the owner
  when it is someone else, Open (full screen in the focused split, as a rail
  pin opens) and a menu to move it or remove it, then the page through
  `ArtifactSurface host="embed"`, as tall as its content up to 480px. Add
  widget follows them.
- **Touch.** Touch Home is the Notifications list: a compact **Widgets**
  section heads its first tab (`views/mobile/home-widgets.tsx`), folded or
  not as the person last left it. Pages take no input (`interactive={false}`)
  and stop at 240px; a tap opens the artifact full screen. Adding and
  removing go through the title menu.
- **Loading.** Nothing is read or mounted until Home has painted and the
  browser is idle (`createIdleStart`): each artifact's origin loads the page
  runtime on its own. A page whose view is refused, or which isn't ready
  within 8 seconds (`ArtifactSurface`'s `onLoadState`), collapses to one
  line, "Couldn't load <name> · Remove"; Home never goes blank for a widget.
- **Native apps.** Widgets and their add actions are web only
  (`useHomeWidgetsAvailable`). The native navigation plugin allows only the
  app's own origins, and WebKit asks it about iframes too, so on iOS an
  artifact's frame is cancelled and opened in Safari. The macOS app's
  Chromium runtime asks only about the main frame.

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
posting. An artifact that shares data, one with a live shared read or an
approved routine its pages may run (which runs as the owner, on their
bill), is passed on only by its owner's post (`has_live_shared_read` in the channel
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
  config {"frozen", "currentOnPublicLink"}, approved_by, team_id, approved_at, revoked_at, revoked_reason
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
  `artifact_shared_read_waiting` inbox notification. When the agent acts for
  the owner, the notice has no sender and reads as from "Your agent"
  (`senderDisplayName`): the inbox drops a notice whose sender is its
  recipient.
- **Approval.** Only the recorded owner, a person signed in to the app (never
  a bot, a program, a team, or a folder's owner), with Owner on the query's
  database, approves, and only the query the current version declares
  (`savedQueryId` in the request; another is a 409). The saved query runs with
  `DatabasesSql::run_saved_query` as the owner: a catalog of its one
  database, capped at view. Saved queries take no parameters, so nothing a
  page or an embed sets reaches the query. Frozen stores the answer once;
  kept up to date re-runs it. Approving again replaces the live grant
  (`replaced`). An answer over `MAX_ANSWER_BYTES` (2 MiB of JSON) is never
  stored: preview and approval answer 422, since every reader and visitor is
  sent the whole answer.
- **Exposure.** The preview counts, of the people the artifact is shared with
  now, those who cannot open the database (`get_users_by_entity` on both):
  advice for the dialog, not a limit.
- **Serving.** `GET /artifacts/{id}/shared/{name}` answers
  `{ result, sharedBy: { name }, refreshedAt, frozen }` from the stored
  answer, never by running a query; 409 `waiting_for_approval` (with the
  owner's name) or 404 `not_shared` otherwise. `SharedReadReader` takes a
  viewer's receipt or a `PublicVisitor` that only the visitor route builds
  after verifying its anonymous token (see [Public links](#public-links));
  `served_read_response` gives both the same contract.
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
  read is checked on the same schedule but never re-run, and so is a read
  held on a public link (see [Public links](#public-links)). A refresh whose
  answer grew past `MAX_ANSWER_BYTES` keeps serving the answer stored before
  and is tried again an hour later; the owner's own refresh answers 422. The
  consumer and the refresher open a span per event and per round, never one
  around their loops.

| Route | Access | Does |
| --- | --- | --- |
| `GET /artifacts/{id}/shared` | view, own view | Every read declared or served, its state, the owner and how many people see it. |
| `GET /artifacts/{id}/shared/{name}` | view | The stored answer. |
| `POST /artifacts/{id}/public/shared/{name}` | a visitor token for this artifact, in the body | The stored answer, for a visitor on the public link. Limited per artifact and address. |
| `GET /artifacts/{id}/shared/{name}/preview` | Owner, in person | The declared query's answer today and who gains it. |
| `POST /artifacts/{id}/shared/{name}/approve` | recorded owner, in person | Share it, frozen or kept up to date. |
| `POST /artifacts/{id}/shared/{name}/revoke` | recorded owner, in person | Stop sharing it. |
| `POST /artifacts/{id}/shared/{name}/refresh` | recorded owner, in person | Re-run it now. |
| `GET /artifacts/databases/{id}/exposing` | view on the database | The artifacts sharing reads of it, for its share dialog. |

The web app shows them in the artifact's Details side panel (the details
sheet on touch; `components/access-sections.tsx`), under Data, beside the
viewer's own consent under Your access; a bar under the header for the owner
whose Review opens those sections, with a count on the side panel toggle; and
the database's share dialog. Channel sharing reads `artifact_grants` rows with
`revoked_at IS NULL` to keep an artifact that shares data passed on by its
owner alone.

## Refresh from a routine

A page asks a routine its owner approved to run now, so data the routine
writes into the artifact's database (from a connected app, through the
routine's code step) is current when someone opens it. `domain/refresh/`,
`outbound/pg_routine_grants.rs`, `inbound/refresh_router.rs`; DSS reads and
runs routines through `outbound/artifact_refresh.rs`.

- **Grants.** An approval is an `artifact_grants` row of kind `routine`:
  `target_id` the routine, `config` `{gapSeconds, revision}`, no database.
  An artifact's live approvals share one name space with its shared reads;
  approving replaces whatever live grant had the name.
- **Approval.** Only the recorded owner, in person, approves, and only a
  routine they own; the approval pins the routine's
  `configuration_revision`. A version declaring another routine or gap waits
  while the approved one serves; a newer routine revision (anyone with Edit
  on the routine can change it) stops refreshes until the owner approves
  again.
- **A request** (`POST /artifacts/{id}/refresh/{name}`, View, signed in, not
  only by the link, 120 per artifact and viewer every 10 minutes) passes
  nothing to the routine. It checks the live grant, that the approver is
  still on their team (else revoked), still the artifact's recorded owner and
  the routine's owner (else revoked), the revision, and that the routine is
  enabled (a paused routine still runs by hand, so this checks it). A run in
  progress answers `running`; one that started within the gap answers
  `fresh`; otherwise it starts one through `POST
  /scheduled-actions/{id}/execute` as an internal caller acting for the
  approver, whose 409 answers `running` and whose 402, 422 and 503 answer
  `allowance_exhausted`, `apps_not_connected` and `unavailable`.
- **Routine facts** come from `GET /scheduled-actions/{id}` (owner, name,
  enabled, revision, apps, agent steps, `claimed`, `last_run`), never its
  `/history`, which grows with every run; a claim younger than 20 minutes is
  a run in progress, and the latest run is the later of `last_run`'s start
  and that claim.
- **Scopes.** `POST /artifacts/{id}/refresh/{name}` is in
  `agent_correlation::scope`'s `ARTIFACT_PAGE_ROUTES`: both artifact scopes
  allow it and every background scope refuses it.

| Route | Access | Does |
| --- | --- | --- |
| `GET /artifacts/{id}/refresh` | view, own view | Every declared or approved refresh: status, terms, routine name, last run. |
| `POST /artifacts/{id}/refresh/{name}` | view, signed in, own view | Ask for a run: `{outcome, lastRunAt}`, or a `RefreshErrorResponse` code. |
| `GET /artifacts/{id}/refresh/{name}` | view, signed in, own view | When the routine last ran and whether a run is in progress. |
| `GET /artifacts/{id}/refresh/{name}/preview` | recorded owner, in person | The routine, its apps, agent steps, enabled, the gap. |
| `POST /artifacts/{id}/refresh/{name}/approve` | recorded owner, in person | Approve the routine and gap shown, pinning its revision. |
| `POST /artifacts/{id}/refresh/{name}/revoke` | recorded owner, in person | Stop letting pages run it. |

The side panel lists them under Routines, with Approve, Review, Open routine
and Revoke for the owner and a count on its toggle while one waits; the
approval dialog names the routine, its apps, whether an agent step costs a
model call each run, and the gap. Someone else declaring or changing a
refresh tells the owner through the shared-read notification.

## Public links

Off until a team admin turns on "Allow public artifact links" (Settings →
Team → General, `team_artifact_settings.public_links_enabled`). Then the owner
can set the link to "Anyone with the link", at View; the share dialog asks
first, says what a visitor sees and offers "View as visitor".

- **Who gets which view** (`ArtifactsApi::audience`, `service/public.rs`),
  by the one rule the credential uses (`runtime_service::page_level`; see
  [API](#api)). Signed out is always a visitor. A signed-in person gets their
  own view when they hold a grant (to them, a channel or a team, read by
  `get_document_grant_access`, which never counts the link) or are in the
  owner's organization, and when they hold more than View or the link is not
  public. Everyone else, here only by the public link, is a visitor:
  `POST /view` refuses them with 403 `link_only`, and the block sends them to
  the public page on that refusal alone. The artifact, version, file and
  signed-in shared-read routes refuse them the same way, so a visitor gets
  only the current version and stored answers, through the public page,
  which also stops serving when the team turns public links off.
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
  `GET /artifacts/{id}/shared/{name}`. It is limited to 600 reads per
  artifact and address every ten minutes. The frame's visitor mode sends
  every shared read here (`macro.shared(name)` and the page SDK's own
  `GET /artifacts/{id}/shared/{name}`), with the content token the frame
  holds (`bridge/bridge.ts`, `visitorSharedPath` in `bridge/routing.ts`);
  everything else answers `sign_in_required`. The public page shows the
  artifact through the same `ArtifactSurface` as the block, in visitor mode,
  and reads nothing else: the name comes with the public view.
- **Held on a public link, unless the owner chooses otherwise.** A shared
  read is frozen or kept up to date by its approval, the same for every
  reader. While the public page serves (`PublicLinkFacts::serves`), the
  refresher re-checks a kept-up-to-date read's access but does not re-run it
  (`RefreshOutcome::Held`), so visitors keep the rows it had, unless its
  approval set `currentOnPublicLink`. The server holds it however the link
  turned public; the owner's own refresh still shares today's rows once.
  While the link is public the approval dialog starts on Freeze, and keeping
  a read up to date there sets `currentOnPublicLink`. Turning the link public
  offers, unchecked, to keep the held reads up to date for visitors (each is
  approved again with `currentOnPublicLink`); a failed approval leaves the
  link as it was. There is no separate visitor snapshot.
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

## Remix

`POST /artifacts/{id}/remix` (`ArtifactsApi::remix`, `service/remix.rs`)
makes a new artifact for the caller from the current version of one they can
open, as their own: they own it, its link sharing is off, and, like a new
artifact, a remix made by an agent in a channel starts shared with that
channel. Visitors on a public link are refused, as for reading files.

- **Version 1** is the original's current files, scenes, runtime and
  declarations, saved as "Remixed from <name> version <n>" by the caller.
  Each file's bytes are copied server-side into the remix's own prefix
  (`ArtifactObjects::copy`, an S3 copy), so the remix serves without the
  original.
- **Its own database.** When the original keeps one, the remix gets an empty
  copy of its structure (tables, columns, options and views, no rows), owned
  by the caller (`DatabaseDuplicateService` with
  `DuplicateContents::Structure`, through `ArtifactDatabases::duplicate_structure`).
  Anyone the original is shared with (a grant to them, a channel or a team)
  reads its database through it, so the structure shows them nothing new.
  The link is no such grant: someone here only by the link, or remixing an
  original whose database was removed, gets a fresh one.
- **Shared reads of its own database read the copy.** Each declared shared
  read whose saved query was saved against the original's database names a
  copy of that query, the same SQL saved against the remix's database by the
  caller (`ArtifactDatabases::duplicate_queries`, the databases domain's
  `DatabaseDuplicateService::duplicate_queries`). The caller owns that
  database, so they can approve the read, and it shares their rows, never the
  original's. Only a remixer who got a copy of the structure gets copies of
  the queries, for the same reason. A read of any other database, and every
  read of a remix by link alone, keeps its query.
- **What stays behind:** approvals, data, consents, pins and sharing. The
  declared shared reads and refreshes come over and wait for the new owner's
  approval, which needs them to own the database or routine.
- **The origin** is recorded in `artifacts` and returned as `remixedFrom`
  (`{documentId, version}`; the document id goes null once the original is
  deleted). The gallery counts remixes from it.
- Everything is made, or nothing: a remix whose copy or save fails removes
  its document and the database made for it. The name is "<name> remix"
  unless one is given, cut to fit the 200-character limit.

## Team gallery

The gallery is where a team finds artifacts to open and remix
(`domain/gallery/`, `inbound/gallery_router.rs`).

- **Listing** is the recorded owner's decision, a person in the app
  (`person_only`, as for shared reads; `PUT /artifacts/{id}/gallery` is a send
  in every agent scope), because it shares the artifact with their team. When
  the team has no explicit share of it, listing gives it one at View through
  the documents domain's own sharing edit (`edit_document`, run with the
  owner's receipt) and records that it did (`gallery_team_share`), before
  making it: a share that then fails leaves the artifact unlisted. A team
  share that already exists is kept as it is. An owner on no team has no
  gallery (400).
- **Unlisting** removes the team share only when the listing made it and it
  is still View; a share the owner set, or raised since, stays.
- **Reading** (`GET /artifacts/gallery`) lists the artifacts listed in the
  caller's team (`gallery_team_id`, the owner's team when they listed it,
  through the partial index `artifacts_gallery_team_idx`) whose owner is
  still on it (`owner_team`), out of the trash, at most 200, newest saved
  first, with their current version and remix count, then keeps only those
  the caller can still open (one batch access query): the owner can take the
  team share back in the share dialog without unlisting. An owner who moves
  team lists again in the new one. A caller on no team gets an empty list,
  not a refusal, so an agent's program can look before writing a page.
- **In the web app** the gallery is one tab of the Artifacts page,
  `/app/artifacts` (`block-artifact/gallery-route-view.tsx`), which lists
  every artifact the person can open: their own and those shared with them
  come from the Soup listing narrowed to file type `artifact`
  (`useArtifactDocuments`, the 200 newest), the team's listings from
  `GET /artifacts/gallery`, merged by document (`core/gallery.ts`). A person on
  no team has the page without the gallery tab. It is reached from the rail's
  Artifacts button above pinned artifacts and, on a phone, from the dock's
  More drawer. Desktop shows cards, touch a list; each opens or remixes its
  artifact. The owner on a team lists one from the Team gallery card of its
  share dialog, which says what the team will see; every viewer finds Remix
  in its title menu.
- **Previews.** Each card (on touch, each row) leads with a picture of
  its artifact's page, rendered on the server; see [Previews](#previews).

## Previews

A picture of an artifact's current page for its card on the Artifacts page
(`domain/preview/`, `outbound/pg_records/previews.rs`,
`inbound/preview_router.rs`, `inbound/preview_renderer.rs`), rendered in the
AI editing worker's headless browser (`services/ai-editing-worker`,
`POST /artifact-preview`) and stored once per version.

```text
save ──VersionSaved──▶ artifacts.preview_due_at (30 s later; a burst renders once)
                              │ renderer loop on each DSS process, every 15 s
                              ▼ claim (lease 2 min, FOR UPDATE SKIP LOCKED)
DSS ──POST /artifact-preview (internal key)──▶ worker: Chromium at 1280×800, scale 0.5
   frame URL + content token (owner, current version)      │ opens artifact-render.html
   read credential (owner, artifact_view, 2 min)           ▼ (app origin) → frame → page
   own database id                         page ready, requests settled ──▶ WebP 640×400
                              ◀───────────────────────────────────────────────┘
S3 artifacts/<id>/previews/<version>.webp, artifacts.preview_version
card ──GET /artifacts/{id}/preview──▶ the newest picture (view, not a visitor)
```

- **What the picture shows.** The page is rendered as its owner, but the
  render host (`apps/web/artifact-render.html`,
  `block-artifact/views/render-entry.tsx`) performs its requests with the
  bridge held to reads and refuses consent: only the page's own database and
  its shared reads go out, which everyone the picture is served to reads
  through it. Anything the page would read as a person is refused
  (`consent_required`), so it shows its own empty or signed-out state there.
  The owner's credential reads more of the database than a reader's, and
  anyone with Edit can publish the page that runs under it, so the render
  host allows only the own-database reads every reader can make
  (`isViewerOwnRead` in `bridge/routing.ts`: the database, a table's
  changes, a row's history, a view's positions, a column's casts) and
  refuses the rest (its permissions, at Owner) as `not_allowed`.
  The page is told the viewer is signed in at Can view and has not
  consented. An artifact no person owns renders with no credential: its
  files only.
- **Who sees it.** `GET /artifacts/{id}/preview` takes the document access
  extractor at view and refuses a visitor (403 `link_only`, by
  `ArtifactsApi::audience`): someone here only by the public link sees
  neither the own database nor anything else through the page. It also
  refuses anyone who doesn't read the own database through the artifact
  (`ArtifactsApi::sees_own_database`, a grant to them, a channel or a team;
  a link is none), when it keeps one. 404 until a render has stored one,
  and while a shared read was withdrawn since the last render: the picture
  may show its rows, so it is not served, and the reader's request asks for
  a new render. The answer is the image (`image/webp`,
  `etag: "v<version>"`, `cache-control: private, max-age=300`); the web app
  shows it from a blob URL, so any auth mode works.
- **When it renders.** A saved version asks for a render 30 seconds later
  (`SAVE_DEBOUNCE`), at the version current then; a reader asks again when
  the last render finished a day ago or never came (`STALE_AFTER`), since
  the page's data changes without a save. Each DSS process runs one render
  at a time, claiming each just before it renders (every 15 seconds while
  none are due), so a render never outlasts its two-minute lease; claims push
  `preview_due_at` out by the lease, so a render that dies is retried, and
  finishing clears it only while it still holds that lease, so a save made
  during a render asks for another. Three failed attempts give up until a
  save or the next day. A slower render of an older version never replaces
  a newer picture (`GREATEST`).
- **Storage.** `artifacts.preview_version`, `preview_checked_at`,
  `preview_rendered_at` (the last render that stored a picture, which a
  withdrawn shared read is compared with, less the lease), `preview_due_at`
  and `preview_attempts`; the queue reads
  `artifacts_preview_due_idx` (rows with a render due only). Images live
  under the artifact's prefix, which permanent deletion already removes. The
  renderer refuses an image over 512 KiB, and so does DSS, which also checks
  it is WebP.
- **Cost.** One browser render per saved burst and per day an artifact's
  card is looked at; reading the page costs a database row and an S3 read
  per card, with no frames, tokens or credentials in the reader's browser.
- **Secrets.** The frame URL (its fragment carries the content token) and
  the credential are never logged by DSS or the worker; `RenderRequest`'s
  `Debug` redacts both.

## Agent surface

`macro.artifacts` in the SDK (`packages/sdk/src/entities/artifacts`), which
code-mode agents and SDK users share: `create`, `byId`, `gallery`, and on an
`Artifact` (a `Document`) `current`, `versions`, `pageVersion`, `files` (read
back), `publish`, `restoreVersion`, `remix`, `remixedFrom` and `database()`.
Listing in the gallery is the owner's, in the app, and not in the SDK. `publish` sends every file of
the new version, and `database: true` (or a `Database` the owner owns) for a
page that keeps data; it is refused when someone saved after its base
version. The namespace's `@agent` guidance tells agents what a page cannot do
(no network, CDN, forms or popups; relative URLs), never to write workspace
data into a page's files, and to bring a connected app's data in through a
routine that writes the artifact's database, declared under `refresh` so the
page can run it with `macro.refresh(name)`. A shared read declares a
`SavedQuery` (one found by id with `SavedQuery.byId` serves); a refresh
declares a `Routine` and `gapSeconds` (300 by default). The refresh routes
are the web app's and are skipped there. `POST /view`,
the database ops route, the runtime's routes and the public link's routes
are the web app's and are skipped there. There is no AI tool for the channel
bot yet: an agent in a channel publishes through code mode.

## Embeds

A Markdown document embeds an artifact as a document card
(`DocumentCardNode`), and a canvas as a `document` node; both show the page
through `ArtifactSurface` with `host="embed"`. What an embed sets is saved
with the host document and never on the server.

- **Settings.** The card's `blockParams` hold `scene` (a scene id; absent is
  `index.html`), `props` (a JSON object of name → string, number or boolean;
  an entity prop holds the entity id) and `title: hidden`
  (`block-artifact/core/embed-settings.ts`). A canvas node keeps the scene in
  `subpath` and the props in `props`.
- **Validation.** Before the page gets them, props are filtered to those the
  current version declares, each of its declared type, and a scene the
  version no longer has opens the main page. `declares.props` is read from
  the wire, where an entity declaration's field is `entityType`.
- **Nesting.** `artifact` nests in `md` (`ValidNestingCombinations`), and the
  card passes its `blockParams` to the block it embeds. Nested, the artifact
  block is only the page. The card owns that preview instead of caching it on
  the editor: a moved frame reloads anyway, and a changed `blockParams`
  remounts the card. Resizing does not remount it: an artifact card's
  decorator signature leaves out `previewBox`.
- **Height.** The page reports its content height through `onContentHeight`
  (`PreviewState.onContentHeight` to the card), which the card fits between
  48 and 1600px, 320px until reported (`core/embed-height.ts`). A resize by
  hand saves the height in pixels as a number; the default string box means
  fit.
- **Insert.** `EMBED_ARTIFACT_COMMAND` is handled only by Markdown documents
  (`block-artifact/embed-in-markdown.ts`): `/artifact` picks then inserts,
  a pasted link inserts, and a mention turned into a card skips to the last
  step, which asks for declared props.
- **Touch.** On touch the page takes no input (`interactive={false}`) and a
  tap opens the artifact block.
- **Access.** A reader who cannot open the artifact gets the card's existing
  no-access state; the embed never loads.

Everything here is behind `enable-artifacts`; off, an artifact card is a plain
document card again.

## In chat

An artifact an agent presents in a cards widget shows inline in the
conversation as its page (`agent-cards/components/artifact-card.tsx`, which
`ItemCard` picks for a document whose preview says it is an artifact the
viewer can open). The page goes through `ArtifactSurface` with `host="embed"`,
so the frame's rules hold as in a document: the sandbox, the content token,
and consent shown as an overlay with Review, never a dialog the page opens
over the conversation.

- **Header.** The artifact's name, when its routines last refreshed it (or
  when it was updated), **Open beside the conversation** (a new split on
  desktop, the artifact in place on touch) and a caret that hides and shows
  the page. Hiding unmounts the frame.
- **Height.** The page's `macro:size`, fitted between 48 and 640px
  (`CHAT_MAX_HEIGHT`), 320px until reported; taller content scrolls inside.
- **Live frames.** A card's frame mounts only while the card is within one
  transcript height of the visible part of the transcript
  (`createNearViewport` in `@core/util/nearViewport`, observed against the
  transcript's scroller), and unmounts beyond it, keeping its height, so a
  long conversation runs a few pages at most. A page scrolled back to loads
  again. The agent transcript is virtualized and unmounts far rows too, so it
  provides `ArtifactCardMemoryProvider`, which keeps each card's last height
  and hidden state for the conversation: a remounted row takes its old height
  instead of jumping.
- **Touch.** The page takes no input (`inert`, so neither the keyboard nor
  assistive tech reaches inside), the conversation scrolls over it, and a tap
  opens the artifact.
- **States.** While the preview loads, and for a viewer without access or an
  artifact deleted or in the trash (the preview says it does not exist), the
  card is the usual reference tile with its no-access or deleted line. A view
  the service refuses later shows "This artifact couldn't be shown."
- Flag off, an artifact is a reference tile again.

## Traces

`artifact.create`, `artifact.publish`, `artifact.restore`, `artifact.remix`
(source and new document id, version), `artifact.get`,
`artifact.versions`, `artifact.version`, `artifact.files`, `artifact.view`
(document id, version, scene), `artifact.database_rows` (document and
database id, op count), `artifact.visitor_view`, `artifact.visitor_preview`,
`artifact.report`, `artifact.team_settings`, `artifact.update_team_settings`,
`artifact.open_reports`, `artifact.review_reports`, `artifact.audience` and,
for each content request, `artifact.content_request` (host kind, status)
around `artifact.content`
(document id, version, path, viewer hash). The runtime adds
`artifact.credential` (document id, level, scope, limited, consented) around
`artifact.credential.request` to the authentication service,
`artifact.consent.read`, `.grant` and `.revoke`, `artifact.pins` (stored,
shown), `artifact.pin` and `artifact.unpin`, `artifact.home_widgets` (stored,
shown), `artifact.home_widget.add` (document id, whether it was added),
`.update`, `.remove` and `.reorder` (count). In the web app each page request
is an `artifact.page_request` span (kind, write, status, gesture), and each
Present an `artifact.present` interaction (document id, whether the browser
entered full screen). In chat, each mount of a page is an `artifact.chat`
flow (artifact id, `artifact.chat.mount` counting remounts) over its
`artifact.view` and `artifact.frame` phases, and the view request joins it;
**Open beside the conversation** is an `artifact.chat.open` interaction that
the opened artifact view joins. On Home, `home.widgets` covers loading the
list (`home.widgets.list`) and every widget's `artifact.home_widget` flow
(artifact id) over its `artifact.view` and `artifact.frame` phases; adding
one is an `artifact.home_widget.add` interaction (artifact id, source,
whether it remixed) that the remix and add requests join, and Open an
`artifact.home_widget.open` interaction. Tokens and credentials are never recorded.

Previews: `artifact.preview.render_round` per renderer round (claimed)
around `artifact.preview.render_due`, then `artifact.preview.render` per
artifact (document id, attempt, version, outcome `rendered`, `gone`,
`failed` or `gave_up`, failure, bytes) over `artifact.preview.worker` (HTTP
status), whose call carries the trace to the worker's own
`artifact.preview.render` span (outcome, bytes, with `ready` and
`screenshot` phases); `artifact.preview.read` per card (version, whether it
asked for a new render).

Gallery: `artifact.gallery.{listing,set_listed,list}` (document or team id;
`set_listed` records whether listing made the team share or unlisting
removed it, `list` how many are listed and shown).

Shared reads: `artifact.shared_read.{overview,preview,approve,revoke,refresh_now,serve,exposing}`
(document id, name, grant id, row count; never rows), `artifact.shared_read.refresh`
per grant (outcome, row count), `artifact.shared_read.refresh_round` per
refresher round, `kafka.process` → `artifact.shared_read.database_changed` /
`database_deleted` per database event, and `artifact.shared_read.version_saved`.

Refreshes: `artifact.routine_refresh` per page request (document id, name,
grant and routine id, outcome `fresh`, `started`, `running` or `refused`)
around `artifact.refresh.read_routine` and `artifact.refresh.run_now`
(status), whose calls carry the trace to the scheduler, so the run and its
`routine.connected_app_call` spans join it; `artifact.refresh.{overview,preview,approve,revoke,status,version_saved}`.

## Infrastructure

- `infra/stacks/preview-gateway`: the `*.artifacts.<preview domain>`
  certificate and DNS, pointed at the shared gateway ALB.
- `infra/stacks/cloud-storage-service`: that certificate on the gateway
  listener and the host rule forwarding it to DSS.
