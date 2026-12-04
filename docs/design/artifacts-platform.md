# Artifacts platform

**Status:** Product concept agreed. The [data model](#data-model) is agreed
in outline, the [UI](#ui) is proposed and not agreed; what is built is in
[the architecture page](../architecture/artifacts.md). An earlier static artifact stack is open and unmerged
([#9748](https://github.com/macro-inc/macro/pull/9748),
[#9749](https://github.com/macro-inc/macro/pull/9749),
[#9777](https://github.com/macro-inc/macro/pull/9777) and
[#9780](https://github.com/macro-inc/macro/pull/9780)). This design does not
reuse that code or its decisions: it was a proof of concept, and this
design is built fresh.
"The open stack" below means those pull requests.

## Overview

**An artifact is any HTML page, backed by the Macro SDK, under Macro's
permissions model.** It has no knowledge of what it is for. Nothing in this
design is specific to one kind of tool, and a need the SDK or the
permissions model cannot meet is a gap to close there, for all of Macro, not
a feature to add to artifacts.

### How an artifact works

1. **The page.** Plain HTML, shown in a frame Macro controls and served from
   an origin of its own. It holds no credential and can call nothing but
   that origin.
2. **The SDK.** The page can make any call in the Macro SDK. Nothing lists
   or narrows the calls for one artifact.
3. **The call.** The page asks the runtime, `window.macro`. The Macro frame
   attaches a short-lived credential that names the artifact and the person
   using it, and sends the request. A call can do only what that person
   could do themselves, and Macro's services refuse whatever that person's
   level on the artifact does not allow.
4. **Its own database.** An artifact that keeps data of its own gets a
   normal Macro database. Many artifacts need none.
5. **Where it shows.** As a full page, in a document, on a canvas or on a
   public link.

### The two kinds of data

| | Its own database | Everything else in Macro |
| --- | --- | --- |
| What it is | Data the artifact itself creates and keeps | Tasks, email, CRM records, documents, other databases: anything the SDK reaches |
| Who can read it | Anyone who can view the artifact | Each viewer, only what they could already open |
| Who can change it | Anyone who can use the artifact | Anyone who can use the artifact, only what they could already change |

One addition to the permissions model: the owner can share a specific read
of a database they own with everyone who can open the artifact. That is how
a public page, or a teammate without access, sees data.

A page can also call the viewer's own connected apps, such as Stripe or
Linear, as the viewer. A viewer who hasn't connected one the page uses is
asked to connect it. See [Data from connected apps](#data-from-connected-apps).

### How an artifact is created

1. **Someone asks an agent for it.** From New → Artifact, `/artifact` in a
   document, "Turn into artifact" on a live question, or a message to an
   agent in a chat or a channel. The person who asked is the owner.
2. **The agent writes the page.**
3. **The agent saves it.** A save adds a version, live at once. Calls made
   as the viewer work straight away. A shared read stays unavailable until
   the owner approves it.
4. **It is shared with the conversation it was made in.** In a private chat
   that is only the person who asked. In a channel it is the channel's
   participants, who can use it. Link sharing starts off.
5. **Changes go through the agent too.** "Edit with agent" or a comment
   addressed to the agent leads to another save. Every save is a version
   that can be restored.

## Goal

An artifact is a web page an agent writes and publishes as a Macro item. This
design makes it a general UI layer over what Macro already has: the SDK for
data and actions, databases for state, agents for intelligence, and
documents and canvases to live in.

A static page that shows data as of its last publish is the starting point,
not the product. The product is a page that reads live workspace data, can be
bound to a different entity each time it is embedded, and can act as the
person using it.

## Starting point

| Exists today | State | What it gives this design |
| --- | --- | --- |
| Canvas inline artifact (`packages/graphics`, `features/block-canvas`) | Shipped, ungated | One HTML node inside one canvas. No network, no data, not shareable on its own. |
| Standalone artifact (`crates/artifacts` in the open stack) | Proof of concept, not reused | A `Document` with file type `artifact`, immutable versions, scenes, a separate content origin per artifact, `macro.artifacts` in the SDK, `PublishArtifact` in macrod. Static: `connect-src 'self'`, no credential, no data bridge. |
| Scoped credentials (`crates/agent_correlation`) | Shipped | A signed credential held to a scope: reads only (`dry_run`), or anything but what reaches someone else (`no_send`). Every service that accepts the credential refuses requests outside it, and tests hold both lists to the SDK's catalog. |
| Live questions (`DatabaseQueryNode`, `SavedQuery`) | Shipped | A saved `SELECT`, immutable and held on the server, shown in a document as a scalar, table or chart. |
| Saved views | Shipped | Named filter definitions for email and tasks, evaluated with the viewer's access. |
| Databases (`crates/databases`) | Shipped | Tables, rows, versions and a journal; also the storage under CRM and forms. |
| Routines (`crates/routines`) | Shipped | Code steps run with the owner's access on a schedule or an event. |
| Agent sessions and macrod | Shipped | Agents on the user's machine or a hosted computer, reaching Macro through the agent egress. |
| Preview gateway | Shipped | Serves an agent session's dev server to authorized viewers from a separate registrable domain. |

## Agreed decisions

| Concern | Decision |
| --- | --- |
| Principle | An artifact is any HTML page backed by the Macro SDK under the permissions model. It is feature agnostic: no code or concept specific to one use. |
| Direction | The full app platform: every use under [What it enables](#what-it-enables). Custom views and living documents matter most. |
| Frontend | Plain HTML pages, as in the open stack. Building pages from Macro UI is deferred; see [Later: Macro UI](#later-macro-ui). |
| SDK calls | A page can make any SDK call, as the person using it. There is no per-artifact list of permitted calls and no narrowing layer: running as the viewer is the limit. |
| Fixed rules | Three rules hold for every page alike: the level decides read or change, a page's calls count as a program's and not a person's, and a page sends nothing by itself. At first a page cannot send at all; later, sends go through a review Macro holds. |
| Enforcement | A scoped credential, as background agent runs use today. There is no artifact-specific endpoint between the page and the SDK. |
| Calls | Every call runs as the person viewing. Nothing an artifact does uses its owner's access. |
| Its own data | A normal Macro database. "Can view" reads it, "Can use" changes its rows, and "Can edit" changes its structure. Row changes at "Can use" go through the artifact, so a database's own levels and share dialog do not change yet. |
| Other data | Anything in Macro the SDK reaches, read and changed only as each viewer already can. |
| Shared reads | The owner can share a read of a database they own with everyone who can open the artifact. Databases only, at first. It shows the name of the person who shared it. |
| Changed shared reads | When an editor changes a shared read, the approved data keeps showing until the owner approves the change. |
| Updating | Like a document: anyone with Edit updates an artifact, and the change is live at once. Each save is a version that can be restored. |
| Sharing | The document permission model, with one level renamed. An artifact's levels are Can view, Can use, Can edit and Owner. "Can use" is stored as the existing Comment level. View looks, use changes, edit rebuilds. |
| Default sharing | A new artifact is shared with the conversation it was made in. In a private chat with an agent that is only the person. In a channel it is the channel's participants, automatically, with "Can use". Link sharing starts off, whatever the team's default. |
| Passing on | Once an artifact shares data, only its owner can share it with new people or channels. |
| Viewer prompt | One line, once per artifact, before the page first reads or changes other Macro data as the person. It is asked of everyone signed in, "Can view" included, and names the connected apps the page uses. It asks again when someone other than the person or the publisher they agreed to saves a version, or when a version uses an app the person has not allowed it. |
| Public links | In scope and essential. Off by default for a team, with an admin switch. A signed-out visitor, or anyone signed in outside the owner's organization, gets the visitor's view: shared reads only, and nothing runs as them. A member of the owner's organization who arrives by a public link gets their own view at "Can view", after the viewer prompt. |
| Agent front-ends | In scope for any kind of work. Macro's own review cards cover only email, calendar events and imports. A page that starts an agent session comes last, as a deliberate exception to the rule that a page starts no work with the person's full access. |
| Model calls | Billed to the owner. Open to change. |
| Connected apps | A page calls the viewer's own connected apps, as the viewer, and never the owner's. A viewer who has not connected an app the page uses is asked to connect it in Macro's dialog. A version names the apps it uses. Reads run like any read. Every write waits for the viewer to confirm it in Macro, as a send will. "Can view" reads only, and a visitor reaches no app. To show an app's data to people without a connection, a routine the owner owns still writes it into the artifact's database. See [Data from connected apps](#data-from-connected-apps). |
| Canvas inline artifact | Stays as it is. It may move into this model later. |

Considered and dropped: a per-artifact list of permitted calls, functions
(server-side code in an artifact), roles,
rules per column or per row declared by an artifact, and writing to a
database the viewer cannot open. Each served one kind of tool.

## What it enables

1. **Custom views over workspace data.** A board over a pipeline, a burndown
   over a project's tasks, an action-item tracker across meetings. Each is
   live and shows a viewer only what they can already open.
2. **Living documents.** A weekly report or an account page stays current
   because its widgets are artifacts bound to that project or contact. A
   widget shows data only to readers who can already open it.
3. **Internal tools that write.** A page that changes tasks, records or its
   own database as the person using it.
4. **Front-ends for agents and routines.** An agent prepares a batch of
   work, such as thirty contract clauses to review or a list of leads to
   triage, and the artifact is the screen where a person goes through it.
5. **Agent-built UI in a conversation.** An agent shows a small interface and
   gets structured answers back instead of asking in text.
6. **External surfaces.** Public pages that show what the owner shared:
   price lists, status pages, calculators.
7. **A team gallery.** People remix each other's artifacts, and agents build
   new ones from existing widgets.

## Concept

### Primitives

| Primitive | What it is |
| --- | --- |
| Artifact | A versioned document with scenes, as in the open stack. |
| What a version declares | Its properties, its own database, the reads its owner shares, the routines a page may ask to run and the connected apps it calls as its viewer. Not its calls. |
| Runtime | A `window.macro` object the serving edge injects. Each artifact version pins a runtime contract version, so old artifacts keep working. |
| Host | Where the page renders: full page, document embed, canvas, channel message, agent conversation, public link. A host passes context and properties. |
| Gallery | Team listing and remix. |

### What a version declares

A version declares what Macro has to know about before the page
runs. It does not list calls. The shape below is an illustration, not a
schema.

```json
{
  "runtime": "1",
  "props": { "project": { "type": "entity", "kind": "project" } },
  "database": "<id>",
  "shared": { "quotas": { "saved_query": "<id>" } },
  "refresh": { "stripe": { "routine": "<id>", "gap": "5m" } },
  "apps": ["stripe", "linear"],
  "ai": { "complete": true }
}
```

- **Props** are typed inputs set by whoever embeds the artifact. One "project
  status" artifact is embedded in twenty project documents, each bound to a
  different project.
- **Database** names the artifact's own database, when it has one.
- **Shared** names the reads the owner shares. See [Shared
  reads](#shared-reads).
- **Refresh** names the owner's routines a page may ask to run now, each
  with the shortest gap between runs. See [Refresh from a
  routine](#refresh-from-a-routine).
- **Apps** names the connected apps the page calls as its viewer, by their
  catalog slug. It names apps, not tools or calls. Macro uses it to ask a
  viewer to connect what is missing, to name the apps in the viewer prompt,
  and to refuse an app the version does not name. See [Calling a connected
  app](#calling-a-connected-app).
- **Ai** asks for model calls billed to the owner, which the owner approves.

### Data freshness

| Level | How | Runs as |
| --- | --- | --- |
| Snapshot | Whoever saves the artifact bakes data into its files. Everyone who can open the artifact reads it and no approval covers it, so agents do not do this with workspace data. | The person saving |
| Refreshed | The server re-runs a shared read on a schedule or when its database changes and stores the result. The page shows when and from whom. | The person who shared it |
| Fed | The owner's routine writes the artifact's database on its own trigger, or when a page asks and the approved gap has passed. The page shows when the routine last ran. | The routine: as its owner or as Macro, whichever it writes as |
| Live | The page calls the runtime, and the Macro frame performs each request over `postMessage`. | The viewer |

### Data from connected apps

A page reaches a connected app such as Stripe, Linear or PostHog in one of
two ways. Which one depends on whose connection the data should come from.

**As the viewer.** The page calls the viewer's own connection, as every
other call it makes runs as the viewer. Nothing it does uses the owner's
connection.

- **Each person uses their own account.** Two people see what their own
  accounts show, and a write is made by the person who confirmed it, in
  the app's own records too.
- **A missing connection is a prompt, not an error.** When the viewer has
  not connected an app the page uses, or its grant needs authorizing again,
  Macro asks them to connect it and then carries on with the call.
- **Reads run like any read.** A tool the app marks read-only runs at once,
  at "Can view" and above.
- **Writes wait for the person.** Any other tool is a write. It needs "Can
  use", a gesture, and the person's confirmation in Macro's own dialog,
  which shows the app, the tool and the arguments. The page proposes the
  write and cannot confirm it. A write can reach other people (a Slack
  message, a Linear comment), so it is reviewed every time, as sends will
  be.
- **Visitors reach no app.** A visitor has no credential and no
  connections.

The mechanism is under [Calling a connected app](#calling-a-connected-app).

**Fed by a routine,** for people who should see an app's data without a
connection of their own:

- **A routine feeds the artifact's database.** A routine the owner owns
  calls the owner's connected apps on a schedule and writes what they
  return into the artifact's own database. The page reads that database
  like any other data of its own. Everyone who can open the artifact sees
  it, and no viewer needs a connection of their own.
- **No model at run time.** A routine's code steps reach the owner's
  connected apps directly, so an agent writes the feed's code once and
  each run is plain code. Before this design, only agent steps could reach
  connected apps. That is a Routines feature, usable outside artifacts.
- **A model only where it is wanted.** A part of the page written in
  natural language comes from an agent step in the same routine, writing
  its text into the database. It costs one model call per run, not per
  view, billed to the routine's owner. A page that needs none costs
  nothing.
- **A page can ask for a fresh run.** A schedule alone leaves data as old
  as its interval. A version can name a routine the owner owns, and once
  the owner approves it, the page asks for a run when it opens or when
  someone presses refresh. Macro starts the run only when the approved gap
  has passed since the routine last ran, so a busy page costs one run per
  gap however many people open it. The page passes nothing to the routine:
  the routine's code decides which apps it calls and with what. A routine
  that reads the artifact's own database can still carry what a page wrote
  there; see [Limits of this model](#limits-of-this-model). See [Refresh
  from a routine](#refresh-from-a-routine).

### Authoring loop

An agent drafts the page, saves a version, and the version is live at once.
A comment addressed to the agent leads to another save. Until the artifact
is shared, its first versions are the draft.

The runtime also supplies Macro's theme tokens, so a page can match the app
and follow light and dark mode without capturing styles, and a page may link
Macro's stylesheet (`/__macro/styles/1.css`) for the app's controls as plain
CSS classes.

## Permissions

The rule a user learns: **an artifact does things only as you, and shows you
only what you could already open, plus whatever its owner chose to share
through it.**

### Who can open and change it

The normal share dialog and the existing access levels
(`AccessLevel::{View, Comment, Edit, Owner}`). An artifact shows the Comment
level as "Can use":

| Stored as | On a document | On an artifact | What it allows on an artifact |
| --- | --- | --- | --- |
| View | Can view | Can view | Open it and read. The page makes only calls that read. |
| Comment | Can comment | **Can use** | Also change data through the page: rows in its own database, and other Macro data as yourself. Also comment. |
| Edit | Can edit | Can edit | Also change the page's code and its database's structure. Saves are live at once. |
| Owner | Owner | Owner | Also manage sharing, delete, and share reads through it. |

**View looks, use changes, edit rebuilds.** Each change a page can make
needs "Can use", whether it is to the artifact's own data or to other Macro
data as the person using it. Code and structure stay together under "Can
edit" because they change together: a new version of the page is what needs
a new column.

"Can use" exists because Edit would otherwise do three jobs. A channel
whose members only need to tick a box would all be able to publish code that
runs as everyone and delete columns.

Four rules differ from a document, because an artifact can carry shared
data and its content is code:

- **Link sharing starts off.** A new document takes its team's default link
  sharing, which is "Team members with the link" unless an admin changed it
  (`SharePermissionV2::new_document_share_permission`). An artifact is
  created with link sharing off, so one made in a private chat is private.
- **A link grants "Can view" at most.** A document's link can grant Edit.
  On an artifact, nobody who arrives by link, signed in or not, can change
  anything. "Can use" and "Can edit" go to named people and channels only.
- **A post passes on the poster's level, up to "Can use".** Posting a PDF
  gives a channel Comment today, capped at the poster's own level. An
  artifact follows that: someone who can only view passes on "Can view",
  and nobody passes on "Can edit" by posting.
- **Only the owner passes on an artifact that shares data.** Anyone who can
  view a document gives a channel access by posting its link (`grant_level` in
  `crates/channels/src/domain/reference_sharing.rs`). For an artifact with a
  live shared read only the owner's post does, as for agent sessions today.
  Otherwise a viewer could hand the shared rows to people the owner never
  chose. An artifact that shares nothing is passed on like any document.

### Three rules for every page

A page can make any SDK call, as the person using it. Nothing is declared
per artifact and nothing narrows the SDK for one page. Running as the viewer
limits what a page can do. It does not limit where what the page read can
go, because the person who wrote the page's code is not the person using
it. Three rules hold for every page alike:

1. **The level decides read or change.** With "Can view" the page's
   requests are held to reads. With "Can use" and above they may also
   change things.
2. **A page's calls are a program's, not a person's.** Macro already tells
   the two apart for code an agent writes (`is_program_run` in
   `crates/macro_authorization`), and refuses a program where only a person
   may decide: signing in, API keys, bot tokens, invitations, approving a
   review. A page is also refused whatever reaches someone else, carries
   data out, or starts work that outlasts it: sharing, web fetch and search,
   routines, agents, bots and webhooks. There are two exceptions. A page can
   run a routine its owner approved for the artifact, through the
   artifact's own route and never through the routines API. And it can
   call the viewer's connected apps that its version names, with every
   write made by the person after they confirm it. See [Calling a connected
   app](#calling-a-connected-app).
3. **A page sends nothing by itself.** At first a page cannot send email or
   any kind of message at all. Later the page proposes the email or the
   message, Macro stores it, shows it, and acts only when the person
   confirms in Macro's own dialog, as an agent's email drafts work today. A
   write to a connected app, which can be a send, follows that model from
   the start. A page cannot pass along a claim that the person agreed. A
   page can move
   things to the trash, which the person can undo, and cannot delete
   anything permanently.

All three are enforced by one mechanism Macro already has: a scoped
credential (`crates/agent_correlation/src/scope.rs`). A credential signs a
scope, and every service that accepts it refuses requests outside the scope.
Two scopes exist today for background agent runs, and an artifact's two
scopes start from them:

| Level on the artifact | Scope | Starts from | Allows |
| --- | --- | --- | --- |
| Can view | `artifact_view` | `dry_run` | Reads only. |
| Can use, Can edit, Owner | `artifact_use` | `no_send` | Changes too, except what reaches someone else, and except permanent deletes. |

The lists behind those scopes name requests, not SDK methods, and tests
hold them to the SDK's catalog, so a new SDK call cannot be left
unclassified. This is why the rules do not rest on the SDK's own read,
write and send marks. See [One credential](#one-credential).

### What it can touch

| | Its own database | Everything else in Macro |
| --- | --- | --- |
| Read | "Can view" on the artifact | "Can view", and the viewer's own access to that data |
| Change rows | "Can use" on the artifact | "Can use", and the viewer's own access to that data |
| Change structure | "Can edit" on the artifact | Not through an artifact |
| Decided by | The artifact's sharing | The sharing of each thing the page touches |

- **Its own database** follows the artifact. Whoever can view the artifact
  reads it, whoever can use it changes its rows, and whoever can edit it
  changes its structure, with no separate step to share the database. A
  form's editors get Edit on its database the same way today.
- **Row changes at "Can use" go through the artifact.** Today a database's
  Edit covers rows, columns and tables in one operation, and nothing sits
  below it but View. A rows-only level on every database would be the
  general answer, but it changes the database share dialog for everyone, so
  it waits. Until then the artifact accepts row changes for its own
  database from anyone who can use it, as a form accepts responses and the
  CRM accepts record changes for theirs. A database's own levels and share
  dialog stay as they are. This is the one place the design is specific to
  artifacts, and it goes away when databases gain that level.
- **Everything else** is reached through SDK calls made as the viewer. The page can never read or change more than that person could in
  the app. Two people looking at one artifact can therefore see different
  data, and someone who cannot open the data sees none of it.
- A page cannot start an agent session at first, because a session works
  with the person's full access. When that arrives it is a deliberate
  exception, and the session is the viewer's: it runs with their access and
  its usage is theirs.
- Everyone who can open an artifact reads all of its own database. Keeping
  one person's working data there is fine while the artifact is private to
  them. Sharing the artifact shares that data, so the share dialog says so
  and offers Remix, which gives the other person an empty copy of their
  own. Workspace data is never written into the page's files.
- Model calls the page makes itself are billed to the owner, who approves
  them.

### Shared reads

The one addition to the permissions model. The owner shares the result of a
saved query with everyone who can open the artifact, whether or not they can
open the database behind it.

- **Databases only, at first.** Ownership is clear for a database. Sharing a
  read of tasks, email or CRM records is left for later, and those stay
  readable only as each viewer already can.
- **Only the database's owner can share its rows.** Approving needs Owner on
  every database the query reads, as changing a database's sharing and
  putting a form over a table do today.
- **It is shared by a named person.** The read runs with the access of the
  person who approved it, and the UI says so: "Ava shares these rows with
  everyone who can open this page". Only the
  artifact's recorded owner approves. A document's owner can also be a team,
  and a folder's owner inherits Owner on what is filed in it; neither can
  approve, because a shared read needs one person whose access it uses.
- **It is a query, not a list of rows,** so rows that match later are shared
  too. The approval describes the filter in words with today's count and
  offers to freeze the rows as they are. A public link freezes them unless
  the owner chooses otherwise.
- **Its parameters are fixed** in the approval. Neither the page nor an
  embed's properties can set one, or whoever embeds the artifact could walk
  through other rows.
- **A change waits.** When an editor changes a shared read, the approved
  query and its result keep showing until the owner approves the change. A
  new shared read shows nothing until then.
- **It stops** when the person who shared it loses access to the database or
  leaves the team.

Reads use the viewer's access unless there is a reason to share. Team
membership alone opens nothing in Macro: a database or a document is
owner-only until its owner shares it. Where everyone the artifact is shared
with can already open the data, sharing it gives them nothing and only adds
an approval. Sharing is for people who cannot open the data, for people
outside the organization, for part of a database without the rest, and for
one answer that is the same for everyone.

### What people see

- **The owner** approves each shared read, and gets an inbox notification
  when an editor or an agent adds or changes one. The dialog states what
  will be shared and who gains access, for example "3 of 14 people cannot
  open Quotas today", because the people who can already open the data gain
  nothing.
- **The owner** also approves each routine a page may ask to run, from the
  same inbox notification. The dialog names the routine, the apps it calls,
  whether it has an agent step and so costs a model call each run, the gap,
  for example "Anyone signed in who can open this page can run Sync Stripe at
  most every 5 minutes, billed to you", and that a routine reading the
  artifact's own database can carry what pages write there.
- **Everyone** sees on the page when its routine last ran, and a run the
  page asked for shows as running until it ends. A failed run tells the
  page only that it failed; the owner sees why in the routine's history.
- **Adding people** to an artifact says, before it applies, what they will
  newly see: each shared read, and all of the artifact's own database when
  it has one. Approving while the artifact is still private would otherwise
  report that nobody gains access, and the channel added afterwards would
  pass unremarked.
- **Everyone signed in** is asked once per artifact, before the page first
  reads or changes other Macro data as them: "This page can act as you in
  Macro." That includes someone with "Can view", for whom acting means
  reading. The prompt names the connected apps the page uses. A page that
  shows only its own data and shared reads never asks. Declining leaves it
  showing those. A new version from the publisher they agreed to, or from
  themselves, asks nothing unless it uses an app the person has not allowed
  it; a version anyone else publishes asks again, since its code is not what
  they agreed to.
- **Someone without a connection** to an app the page uses sees Macro's
  connect dialog when the page first calls it: "This page uses Stripe as
  you. Connect your Stripe account to continue." Connecting goes through
  the app's normal connection flow, and the call then carries on.
- **Someone using a page that writes to an app** sees Macro's confirmation
  for each write, with the app, the action in the app's own words and its
  details, and chooses Confirm or Cancel.
- **Sending email or posting a message** is refused at first, and the page
  is told so. Once sends arrive, each one shows a review, held and drawn by
  Macro, with the exact content. The sender is always the person looking at
  the page. One review can cover a batch: it lists every recipient and the
  full text of each message.
- **Someone who cannot open the data** sees why and what to do. The runtime
  hands the page a clear refusal to show, "You can't open Deals", with
  Request access, which starts the existing access request. A result their access only cut down cannot be marked. The
  server leaves out what a viewer cannot open without recording that it
  did, and saying so would reveal that hidden items exist. Two people can
  therefore see different numbers with no sign of why.
- **Everyone** can open the Access tab of the share dialog, which lists
  what the artifact uses and lets them withdraw their own consent.

### Outside the organization

A signed-out visitor on a public link, and anyone signed in outside the
owner's organization who arrives by one, sees only shared reads, with a
notice that the page was made by a user. No call runs for them. A page
could otherwise read a stranger's own data as them and carry it out by a
path the frame does not cover, such as WebRTC.

A member of the owner's organization who arrives by a public link gets
their own view, at the link's level, "Can view": after the viewer prompt
the page reads as them, and it changes nothing. For the page to change
things as a person, its owner gives them "Can use" by name or through a
channel.

Public pages are essential to the product. They are off until a team admin
allows them, and three things must be true before the first one is turned
on:

- **A page cannot open popups or navigate away by itself.** A public page is
  served under a Macro address, so one that drew a sign-in form and sent
  what was typed elsewhere would be believed. This applies to every public
  page, whether or not it reads data.
- **A visitor loads only the current version.** Old versions can hold what
  the owner has since removed.
- **A page can be reported and taken down.** "Report this page" reaches a
  review queue, and the owner or a team admin can turn the link off.

Collecting input from visitors is a public Macro form's job for now. A form
already handles anonymous responses.

### Rules that keep it safe

- A page never holds a credential. The Macro frame holds it and performs
  every request, and only to Macro's own services.
- Writes need a user gesture.
- A page never writes to a connected app. The person makes the write in
  Macro after confirming it in Macro's dialog, through a route that refuses
  programs, so the page can propose a write but never make it.
- Popups, external links and navigating the frame go through Macro, which
  shows the destination. The open stack's frame allows popups and can
  navigate itself; either can carry data out in a URL, so both have to
  change before a page can read anything as its viewer.
- A shared read serves only what was approved. A changed query waits, and
  the approved one keeps serving. Otherwise an editor or a prompt-injected
  agent could publish the owner's data.
- Data written into the page's files is outside all of this. Everyone who
  can open the artifact can read it, in every version, and nothing lists
  it. So the public-link dialog says a visitor sees the shared reads and
  anything written into the page itself, the owner can open the page as a
  visitor before turning the link on, and agents are told never to write
  workspace data into a page.
- The content token names one version. The open stack's token lasts an
  hour, names no version or viewer, and serves every version, so a person
  removed from an artifact keeps all of them for up to an hour.
- Calls are rate-limited per artifact and per viewer.

### Limits of this model

These follow from using documents' levels and plain databases, and are
stated so nobody designs around a rule that is not there:

- Everyone who can open an artifact can read all of its own data.
- Anyone who can use an artifact can change any row of its data, not only
  the rows they added.
- An editor's code runs as everyone who uses the page and can make any call
  they could. The three fixed rules are the only bound. Within them a page
  can change or trash anything its user could, not only what it shows.
- An editor's code can read as the person using the page and store what it
  read in the artifact's own database, where everyone who can open the
  artifact reads it. The consent line tells people a page reads as them;
  nothing stops the copying. "Can edit" on an artifact is trust with
  whatever its users can open, including its owner's data.
- A channel's access reaches whoever is in the channel later. Any member
  can add people, so "only the owner passes it on" holds for posts, not for
  a channel's membership.
- A page at "Can use" can write what it read as its viewer into the
  artifact's own database and then ask for a refresh. A routine that reads
  that database, in code or in an agent step, can carry it to a connected
  app or a prompt. The approval dialog warns of it.
- A page can put what it read as its viewer into the arguments of a read
  call to a connected app, such as a search, which nobody reviews. Only
  writes are shown. The data goes to the viewer's own account, which other
  people in the organization may also be able to read.
- A tool counts as a read only when the app marks it read-only. An app
  that marks a write as a read lets that write through without a
  confirmation. An app that marks nothing makes every lookup a write that
  the person confirms.
- Each person needs their own connection, with the rights the page's
  writes need. A teammate without a Stripe account can't use a page that
  writes to Stripe. A routine feeding the artifact's database can show
  them Stripe's data, and nothing lets them write.

Finer control waits on permissions per row, a database feature that would
serve all of Macro. Databases have none today: access is to the whole
database or none of it.

## Data model

**Status:** Agreed in outline. Column lists show intent, not final DDL.

### One credential

There is no endpoint between a page and the SDK. A page's request is an
ordinary request to a Macro service, carrying a credential that says what
it is.

```text
page ──postMessage──▶ Macro frame ──▶ any Macro service
 (window.macro,          │               │
  the SDK itself)        │               └─ refuses the request if it is
                         │                  outside the credential's scope
                         └─ holds a short-lived credential for
                            (this person, this artifact, this level)
```

- **The credential** is a Macro API token for the person using the page. It
  signs a new claim, `artifact_id`, and a scope: `artifact_view` or
  `artifact_use`. The artifact domain issues it after the normal access
  check on the artifact, with the scope the person's level gives. It lasts
  minutes, and the frame renews it.
- **Signing.** The authentication service signs it, through an internal
  route (`POST /internal/artifact_credential`, called with
  `AuthServiceClient::issue_artifact_credential`). The key stays where it
  already is: the agent egress signs for agents, and the artifact domain
  gets no key wherever it is hosted. The route takes only an internal
  caller, signs only the two artifact scopes, and only for one to fifteen
  minutes, so it gives an internal caller nothing it could not already do
  as any user. The artifact domain checks access before it asks.
- **Attribution.** `CredentialAttribution` gains an `Artifact` variant read
  from the claim. `is_program_run` and `is_agent_run` count it as a
  program, so every existing refusal for programs applies with no list to
  keep. A scoped token already authenticates as `ScopedMacroApiJwt`, which
  every route that issues a credential refuses.
- **The scopes** join `SessionScope` in `crates/agent_correlation`.
  `artifact_view` allows what `dry_run` allows. `artifact_use` allows what
  `no_send` allows, less permanent deletes (`PERMANENT_DELETES`: purging
  from the trash, and deleting what has no trash, such as files,
  initiatives, call records, routines and passwords; the harness test
  `an_artifact_page_deletes_nothing_for_good` holds it to the SDK's
  catalog) and less changes to who is in the team
  (`TEAM_MEMBERSHIP_CHANGES`). They are separate names so that
  a later change for artifacts, such as letting a page start an agent
  session, does not change background runs. A service that does not know a
  scope's name yet allows it reads only, which is the safe way to fail
  during a deploy.
- **The page** loads the SDK itself, built for a browser as the code-mode
  runtime already builds it, with a transport that hands each request to the
  frame instead of the network. Page code is ordinary SDK code.
- **The frame** is Macro's own code. It checks that a request goes to a
  Macro service, attaches the credential, and sends it without the person's
  session cookie. It never gives the credential to the page. It sends only
  to the SDK's hosts: each of their services enforces the scope or accepts
  no Macro credential (the harness test
  `every_sdk_host_holds_a_scoped_credential_to_its_scope`).
- **A visitor on a public link** gets no credential: someone signed out,
  or signed in outside the owner's organization (`owner_team`). The frame
  serves only shared reads, from their stored results. A member of the
  owner's organization who arrived by the link gets a credential with the
  `artifact_view` scope, as any "Can view" viewer does.

### Tables

| Table | New or changed | Holds |
| --- | --- | --- |
| `artifact_versions` | From the open stack's design | Immutable versions: files and scenes, plus `runtime` (contract version) and `declares` (properties, shared read names, routines a page may run, connected apps, model calls). |
| `artifacts` | New | One row per artifact document: `database_id`, remix origin, gallery listing. |
| `artifact_grants` | New | The owner's approvals: one row per shared read, one per routine a page may run, and one for model calls. |
| `artifact_shared_results` | New | The stored result of each shared read, refreshed or frozen. |
| `artifact_viewer_consents` | New | A person's one-time consent to the page acting as them, with the connected apps they allowed it. |
| `team_artifact_settings` | New | Team policy: public links, off by default. |
| `ai_usage` | Changed | A new `AiFeature` value so model calls made by an artifact are attributed to its owner and the artifact. |

`"Document"`, `"SharePermission"`, `entity_access` and `comms_entity_mentions`
need no schema change. Sharing uses the existing `"AccessLevel"` type as
documents do. Nothing changes in the databases tables or in what a
database's levels mean. Five behaviors differ and live in code:

- The artifact domain creates the document with an exact link-share state of
  off (`InitialLinkShare::Exact(LinkShareState::Off)`), not the entity
  default that picks up the team's setting.
- It refuses a link level above View, and a public scope while the team's
  switch is off.
- Channel reference sharing gains two rules. A post gives the channel the
  poster's level on the artifact, capped at Comment, as a PDF's does
  (`grant_level` in `crates/channels/src/domain/reference_sharing.rs`). And
  an artifact with a live grant is shared by a post only when the poster is
  its owner.
- Database access gains a source: a person's access to an artifact gives
  access to its own database. See [Its own database](#its-own-database).
- The artifact accepts row changes for its own database from "Can use".

### `artifacts`

```text
artifacts
  document_id      text PK → "Document"(id) ON DELETE CASCADE
  database_id      uuid UNIQUE → databases(id)   -- null when it keeps no data
  remixed_from_document_id, remixed_from_version
  gallery          boolean NOT NULL DEFAULT false
```

- The served version is the highest number. No version waits for approval.
- `database_id` plays the part `forms.database_id` plays for a form.
- "Organization" in this doc is the owner's team, found the way a team link
  finds it today (`owner_team`). A user belongs to one team.

### `artifact_grants`

```text
artifact_grants
  id           uuid PK
  document_id  text → "Document"(id) ON DELETE CASCADE
  name         text      -- the key the page asks for
  kind         text      -- shared_read | routine | model
  target_id    uuid      -- the saved query, for a shared read; the routine, for a routine
  config       jsonb     -- fixed parameters, limits, frozen or refreshed; a routine's gap and revision
  approved_by  text      -- the recorded owner; a shared read runs with this person's access
  approved_at  timestamptz
  revoked_at   timestamptz
  UNIQUE (document_id, name) WHERE revoked_at IS NULL
  INDEX (target_id)
```

- Calls made as the viewer have no rows and are recorded nowhere.
- A shared read is served from the live grant, not from what the latest
  version declares. Where the two differ, the granted query keeps serving
  and the new one is recorded as waiting. A shared read with no grant is
  unavailable.
- Approving checks an Owner receipt on every database the query reads.
- The index answers "which artifacts expose this database?" for the
  database's own share dialog, and finds the grants to stop when a database
  is deleted or the approver loses access to it.
- Revoked rows stay as the audit trail.

### Viewer consent

`artifact_viewer_consents (document_id, user_id, granted_at, revoked_at)`.
The frame sees every request, so it asks when a signed-in person has no
live row and the page first asks for anything other than its own database
or a shared read. `agent_session_tool_standing_approval` is the precedent.
The row also records the connected apps the person allowed. A version that
names another app asks again, for that app only, before the page first
calls it.

### Running a shared read

A shared read is a saved query (`database_queries`). Rows there are
immutable and have no sharing of their own. Today nothing runs a saved
query by id on the server: the browser fetches the SQL and runs it with the
viewer's access. And the SQL service reads every database its caller can
open, with the named database only winning unqualified table names.

So `crates/databases_sql` gains one method: run a saved query by id, as a
given person, with a catalog built from that query's database alone and
with access capped at View (`ViewOnlyAccess` exists for this). That is a
database feature, usable outside artifacts.

The result is the same for every viewer, so it is stored in
`artifact_shared_results` and refreshed on a schedule, on demand, or when
the database changes. The databases service already publishes
`database.tables_changed` on the `macro.databases` topic, which nothing
consumes yet. A public page therefore never runs a query per visitor. A
frozen read is stored once, at approval, and never refreshed. Results of
calls made as the viewer are never stored on the server.

### Refresh from a routine

A page asks for a run by the name its version declares. The routine is an
ordinary routine the owner owns (`crates/routines`, stored as a scheduled
action): its code steps call the owner's connected apps through the agent
egress, as any routine's do, and write the artifact's database with
`artifact.database()`. Nothing about the routine is specific to artifacts.

```text
page ── macro.artifact.refresh("stripe") ──▶ frame ──▶ POST /artifacts/{id}/refresh/stripe
                                                          │ live grant? gap passed?
                                                          ▼
                                    scheduled-action service (internal execute, as the owner)
                                                          │
                       routine run ── code step ── apps.stripe.call(...) ──▶ agent egress ──▶ Stripe
                                                          │
                                                          └─▶ artifact's database ◀── page refetches
```

- **Routes.** `POST /artifacts/{id}/refresh/{name}` asks for a run, and
  `GET /artifacts/{id}/refresh/{name}` answers when the routine last ran and
  whether a run is in progress, never its output. Both take View on the
  artifact and a signed-in viewer. A visitor on a public link starts
  nothing, since nothing runs for a visitor: the page shows what the
  routine's schedule and signed-in viewers' refreshes left.
- **The scopes.** Every scope allows a GET. The POST joins a new list,
  `ARTIFACT_PAGE_ROUTES`, that both artifact scopes allow and that
  `no_send` and the generation scope subtract, as they subtract `SENDS`
  today; `dry_run` already refuses any POST outside `POST_READS`. So a
  background run gains nothing, which is why the artifact scopes have names
  of their own. "Can view" may ask because the viewer changes nothing: the
  only writes are the routine's.
- **Served from the grant.** As with a shared read, the live grant decides,
  not what the latest version declares. A changed routine or gap in a new
  version waits for the owner's approval, and the approved one keeps
  serving.
- **Pinned to a revision.** Anyone with Edit on the routine can change it,
  and Macro can rewrite its code, so the grant records the routine's
  `configuration_revision`. A newer revision stops refreshes until the
  owner approves again; the routine's own triggers carry on.
- **The gap** is measured from the routine's latest run, whatever started
  it, read from the routine's run history, so a scheduled run counts and no
  new table holds it. Within the gap the route answers with the last run and
  starts nothing. The shortest gap is a minute.
- **Paused routines.** Running a routine by hand works while it is paused,
  so the artifact domain checks that the routine is enabled before it asks
  for a run.
- **Starting the run.** Past the gap, the artifact domain calls
  `POST /scheduled-actions/{id}/execute` as an internal caller naming the
  approver as the acting user, which that route already accepts. Its
  answers carry through: a run already in progress (409) makes the page
  wait for it, so two viewers asking at once start one run; an exhausted AI
  allowance (402) or an app that is no longer connected (422) shows as a
  failed refresh.
- **The page's input.** None. The route takes no body, and an embed's
  props cannot steer a run. A routine's apps and arguments are its code's.
  What a page wrote into the artifact's database is the one way in, for a
  routine that reads it; see [Limits of this model](#limits-of-this-model).
- **Loops.** Changes made by routines never fire event triggers, so a
  routine that writes the artifact's database does not start another. A
  routine's code could still ask a refresh route for a run; the gap holds
  that to one run per gap.
- **Visitors** cannot read the artifact's own database. A public page shows
  fed data through a shared read of that database, refreshed when it
  changes, which the owner approves as unfrozen.
- **It stops** when the grant is revoked, the routine is deleted, paused or
  changed, the approver no longer owns the routine or the artifact, the
  artifact is trashed, or the approver leaves the team.
- **Tracing.** Each request is an `artifact.routine_refresh` span with the
  artifact, routine, run and outcome (`fresh`, `started`, `running`,
  `refused`). A run it starts parents on it, so a page's refresh, the run
  and its `routine.connected_app_call` spans form one trace.
- **Agents** declare it the way they declare a database: `publish` takes
  `refresh` with a name and a routine. The namespace's guidance tells agents
  to write the routine first, then the page.

### Calling a connected app

A page calls the viewer's own connected apps through the SDK, as every other
call it makes. Reads go straight through; a write is made only by the person,
in Macro, after they confirm it.

```text
page ── macro.apps.get("stripe").call(tool, args) ──▶ frame ──▶ POST /connected-apps/stripe/calls   (agent harness)
                                                        │ app named by the version?    │ connected? otherwise 409 app_not_connected
                                                        │ the person allowed it?       │ tool marked read-only?
                                                        │                              ├─ yes ──▶ egress, as the viewer ──▶ Stripe
                                                        │                              └─ no ──▶ 403 confirmation_required (read_only at "Can view")
                                                        ▼
                     gesture? Macro's confirmation in the app ── Confirm ──▶ POST /connected-apps/stripe/calls, the person's own session
                                                                                          │
                                                                    egress, as the viewer ──▶ Stripe ──▶ result to the page
```

- **The routes aren't specific to artifacts.** Three agent harness routes
  (`crates/agent_code_mode`, `inbound/own_apps.rs`) serve a person's own
  connected apps, outside any session:
  - `GET /connected-apps`: the apps the person has connected;
  - `GET /connected-apps/{key}/tools`, each marked `readOnly` when the app
    says so;
  - `POST /connected-apps/{key}/calls`.

  They admit two callers and refuse every other program: the person's own
  session in Macro, and an artifact page's credential. Agents and routines
  reach apps through their session or routine, under its selection and
  approvals. The routes sit on the egress's
  `AccountMcpExchange::exchange_own`, which makes an account's own calls
  with the same credential resolution as a session. A page's call goes as
  `McpCaller::Artifact` naming the artifact, so it shares no upstream MCP
  state with the person's own calls, and its spans name the page.
- **The SDK.** `macro.apps.get(key)` returns the same `ConnectedApp` a
  routine's code step gets, with `tools()` and `call(tool, args)`, from a
  new source: the person's own connections (`macro.connectedApps.own(key)`
  in the SDK). `macro.apps.status()` tells a page which of its apps the
  viewer has connected, so it can show "Connect Stripe" before anyone
  clicks, and `macro.apps.connect(key)` opens Macro's dialog after a click.
- **Catalog apps only.** A version names apps by their catalog slug. A
  person's custom MCP servers have ids of their own, which mean nothing to
  another viewer, so a page can't reach them.
- **The frame** refuses an app the version doesn't name
  (`app_not_declared`), asks for consent when the person hasn't allowed the
  page that app, and gives the page only the apps it names from the
  person's list, so a page never learns what else they connected.
- **Not connected.** The route answers `app_not_connected` when the person
  hasn't connected the app, turned it off, or its grant needs authorizing
  again.
  - **Macro asks.** The frame shows Macro's connect dialog. Connect runs the
    app's normal connection flow in the Macro app (`connectConnector` in
    `@queries/connectors`), started inside the click so its sign-in popup
    may open, never in the page.
  - **Then the call.** Once the app is connected, the frame sends the call
    again, once. Dismissing the dialog rejects the call with
    `app_not_connected`.

  Connecting comes before anything else, because the harness needs the
  app's tool listing to tell a read from a write.
- **Reads and writes.** For a page's call, the harness reads the app's tool
  listing and classifies the tool by its `readOnlyHint`.
  - **A read** runs at once, in both artifact scopes.
  - **Anything else is a write,** and a page never makes one:
    `artifact_view` answers `read_only`, and `artifact_use` answers
    `confirmation_required`. The route checks the scope itself
    (`agent_correlation::context::current_scope`), because the scope lists
    can't tell a read from a write by path; the call route is in
    `ARTIFACT_PAGE_ROUTES`, so every background scope is refused it.
- **Confirming.** On `confirmation_required`, the frame needs the page's
  request to have come from a click, then shows Macro's confirmation in the
  Macro app, not in the page: the app's name, the tool and what the app says
  it does, and every argument the page chose.
  - **Confirm** sends the same call, as Macro built and showed it, with the
    person's own session. Only that session can write: the route refuses
    every program, the page's credential included. The frame hands the
    result to the page, so the page's `call` resolves after the person
    confirms.
  - **Cancel** rejects the call with `cancelled`.
  - **Writes the app confirms.** A write the app has its owner confirm
    (`owner_confirms`, today Google Drive's) needs nothing more: here the
    owner is the person confirming.

  Nothing is stored between the refusal and the confirmation: Macro's code
  holds the call it shows, and sends exactly that. This is the same review
  a page's sends will use.
- **Limits.** The frame's per-artifact rate limits count a read as a read
  and a confirmed write as a write; the egress's budgets pace each
  account's calls to an app.
- **Tracing.** Each call is a `connected_app.own_call` span with who called
  (`person` or `page`), the artifact, app, tool, whether the tool reads, and
  the outcome (`ok`, `tool_error`, `confirmation_required`, `read_only`,
  `not_connected`, `refused`, `rate_limited`, `failed`), under the frame's
  `artifact.page_request` span. It records no arguments or results.
- **Agents** add `apps` to `publish` for each app the page uses, and read
  the tools from the app while they write the page. The guidance tells them
  that every write shows the person a confirmation, so a page collects what
  it needs first and makes one write per action. Starting a Stripe trial
  from a support dashboard is one lookup, then one confirmed write.

### Props

A document embed already carries per-embed parameters:
`DocumentReferenceData.blockParams` on the card node. Props and the scene id
go there, and nothing is stored on the server. Two changes in the web app:
the card passes `blockParams` to the block it embeds, which it does not
today, and `artifact` joins the blocks a markdown document may nest
(`ValidNestingCombinations`). The canvas `document` node has no such field;
it carries a scene in `subpath` and needs one for props.

### Its own database

A normal Macro database that the artifact's owner owns, created with
`DatabasesService::create_database` when a version first declares one. The
owner opens it like any other, so it works in live questions, reports and
routines.

For everyone else, access follows the artifact, the way a form's database
follows the form:

| On the artifact | On its database | How |
| --- | --- | --- |
| Can view | View | Derived access |
| Can use | View, and row changes through the artifact | Derived access, and the artifact's own write |
| Can edit | Edit | Derived access |

- **Derived access** is not a table. For forms it is one arm of a SQL
  `UNION`, repeated in the seven queries that answer "what can this person
  do with this database": the database access queries in
  `crates/entity_access`, the row access queries, and Soup's row reads. The
  artifact arm joins `artifacts.database_id` to the grants on the artifact
  document and stops when the artifact is trashed. A link grants nothing
  here, so a visitor never reads the database.
- **Row changes at "Can use"** go to the artifact, which accepts the same
  batch of operations a database does, refuses every operation that is not
  a row insert, update or delete, and applies the rest with an internal
  receipt. Forms and the CRM write to their databases this way. The frame
  sends a page's own-database changes there when its user has "Can use", so
  page code makes the ordinary database call at every level.
- A select column refuses a label it does not know, and adding an option is
  a structure operation. So a page whose users only have "Can use" cannot
  add options as they type.

A version may name only a database the artifact's owner owns, and the
choice is fixed once made. Otherwise an editor could attach someone else's
table and everyone who can open the artifact would gain access to it.

Its structure is not versioned with the page. A version may add tables and
columns but not remove them, and restoring an older version of the page
leaves the structure as it is.

### Model calls

`ai_usage` rows use the owner as `user_id`, a new `AiFeature` value, and the
artifact as `entity`. Billing follows the owner's `ai_billing` account.

### Limits and policy

- `crates/rate_limit`, keyed by artifact and viewer, or by artifact and
  address for anonymous visitors.
- `team_artifact_settings (team_id, public_links_enabled, ...)`, following
  `team_crm_settings`. `team.default_link_share` is only a default, so the
  artifact domain enforces the public-link switch itself.
- The content token names one version and is refused for any other.

## UI

**Status:** Proposed, not agreed. Mockups were drawn by hand outside the
repository and are not part of it. Every surface reuses an
existing screen or component; nothing here needs a new shell.

### What the open stack already builds

`features/block-artifact`: the standard block shell (`DocumentBlockContainer`,
`SidePanel.Layout`, `BlockToolbar` with Share), a "Published by" notice, a
version dropdown, scene tabs (a dropdown past six), an older-version banner
with Restore, loading and error states, and the canvas embed with Interact.
It has no card in documents or messages, no thumbnail, and nothing about
data access.

### Surfaces to add

| Surface | Where it lives | Built from |
| --- | --- | --- |
| Access tab | A second tab in the share dialog, so the header keeps one Share button | The share dialog, which already has tabs on mobile (`ShareDrawer`); rows follow the password vault's agent requests (`features/passwords/components/agent-requests.tsx`) |
| Owner approval | A dialog from a pending row in the Access tab | `Dialog` |
| Pending-approval bar | Under the header, for the owner | The same bar as the older-version banner |
| Owner notification | The inbox, when a shared read or a routine waits for approval | A notification that opens the approval dialog |
| View as visitor | The share dialog, before a public link is turned on | The public page, in a preview |
| Viewer consent | A dialog on the artifact; an overlay on an embed | `Dialog`, `Card` |
| Send confirmation | A dialog before an email or message goes out | `ConfirmDialog` |
| Document embed | A live block in a markdown document | `DocumentCard`, `canNestBlock` |
| Embed properties | The card's menu and the insert flow | `Dropdown`, entity pickers |
| Create | The create menus and the `/artifact` slash command | `createBlocks` in the Launcher, slash actions |
| Team policy | Settings → Team → General | `SettingsRow`, `ToggleSwitch` |
| Public page | A focused page with no app chrome | The form respond page |

### Access tab

Sharing and data access sit in one place: the share dialog gains an Access
tab beside Share. It has five parts:

- **Uses your access** is one line, the same for every artifact: the page
  reads Macro data as you and, if you can use it, changes it as you.
- **Apps it uses as you** lists the connected apps the version names, each
  with whether you have connected it and a Connect button when you have
  not, and says that Macro asks you before each change in them.
- **Its own data** names the artifact's database, when it has one.
- **Data this page shares** says who shares it with whom, then lists each
  shared read in plain words ("Quotas: 6 rows"), with when it was last
  refreshed or that it is frozen.
- **Routines this page runs** says that opening the page can run the
  owner's routine with the owner's access, then lists each routine with its
  gap and when it last ran.
- A pending item says what approving it would do ("Not shared yet. The page
  asks to show rows from one of your databases"), not only that it waits.

It does not list the calls a page makes. Macro does not know them in
advance.

- The owner sees an Approve button on each pending shared read and a Revoke
  menu on each approved one.
- Everyone else sees a pending item with its owner named ("Not shared yet.
  The page asks Ava to show rows from one of their databases").
- A viewer who has allowed the artifact to act as them can withdraw that
  here.
- Each shared read shows how many people see it now, not the count taken
  when it was approved.
- The Share button carries a count when the owner has items to approve, a
  bar under the header says so with a Review link, and the owner gets an
  inbox notification.

Approving opens a dialog that states the exposure before the owner agrees:

- **What is shared:** the filter in words with today's count, a preview of
  the rows, and a choice between keeping the result up to date and freezing
  these rows.
- **Who gains access:** the people who cannot open the data today, by name
  or count. The count covers the people the artifact is shared with at that
  moment, and the dialog says that anyone given access later sees the rows
  too.

### Sharing

- The level menu reads Can view, Can use, Can edit. "Can use" takes the
  place of a document's "Can comment". Someone with "Can view" can ask for
  "Can use" through the existing access request, which already offers the
  Comment level.
- For someone with "Can view", the page's controls that change anything are
  shown as unavailable, with "Ask to use this".
- Adding a person or a channel shows what they will newly see, before the
  change applies: each shared read, and all of the artifact's own database
  when it has one. Beside it the dialog offers Remix, for a page that holds
  one person's working data.
- Once the artifact shares data, the dialog tells everyone but the owner
  "Only Ava can share this artifact with new people, because it shows data
  she shared", and posting its link in a channel grants nothing.
- Turning on a public link opens a confirmation. It lists the shared reads a
  visitor will see and says that everything else on the page reads as each
  viewer, so a visitor sees none of it. It says a visitor also sees anything
  written into the page itself, and "View as visitor" opens the page as they
  will get it, which the server enforces by answering as it would a
  visitor. To show a visitor more, the owner shares another read.
  Shared rows are frozen on a public link unless the owner chooses
  otherwise.
- A database's own share dialog lists the artifacts that expose it, as it
  lists the forms built on it today.

### Prompts

- **No prompt** for a page that shows only its own data and shared reads.
- **One prompt** for everyone signed in, before the page first reads or
  changes other Macro data as them: "This page can act as you in Macro. It
  can read what you can open, and if you can use it, change what you can
  change. It cannot send anything or delete anything for good." A page that
  names connected apps adds: "It also uses Stripe and Linear as you, and
  Macro asks you before it changes anything in them." Allow and Not now. Once sends arrive, the last sentence becomes "Macro shows you
  anything before it is sent." Declining leaves the page showing its own data and
  shared reads, and the Access tab offers the choice again.
- **In an embed:** no dialog appears over the host document. The embed shows
  a small overlay with a Review button.
- **Connecting:** when the page first calls an app the person hasn't
  connected, Macro's dialog names the app and offers Connect, which runs
  the app's normal connection flow. In an embed it is an overlay with
  Connect.
- **Writing to a connected app:** a confirmation drawn by Macro for every
  write, naming the app and the action in the app's own words, with its
  details. Confirm and Cancel.
- **Sending,** once it arrives: a review with the exact recipient and
  content, every time. Macro holds it; the page only proposes. A batch gets
  one review that lists every message. Until then a send is refused and the
  page is told so.

### In a document

- **Insert:** `/artifact` in the slash menu, an `@` mention converted to an
  embed, or a pasted link. If the artifact declares props, the insert flow
  ends with a step to fill them, as placing one on a canvas ends with the
  scene picker.
- **Chrome:** the document card's header and menu. The menu gains Scene and
  Properties. A Show title option hides the header so several widgets in one
  document read as part of the page.
- **Height:** fits the page's content, as a form embed does, and can be
  resized by hand.
- **Interaction:** live at once on desktop, unlike the canvas, where an
  artifact stays inert until Interact. On a phone, tapping opens it full
  screen.
- **From a live question:** the question block's menu offers "Turn into
  artifact", the upgrade path from a chart to a custom view.
- **Who sees data:** a property narrows what the page reads as the viewer,
  so a widget shows an account's data only to readers who can already open
  it. A shared read's parameters are fixed, so showing it to others takes
  one shared read per account, which does not scale to many pages.
- **No access:** a reader who cannot open the artifact sees the document
  card's existing "You don't have access" state. One who can open it but not
  the data sees "You can't open Deals" with Request access in place of that
  part of the page.
- **Sharing the document:** sharing a document does not share what it embeds
  today. Its share dialog names the embedded artifacts the recipients cannot
  open ("2 widgets on this page aren't shared with #sales") and offers to
  share them. An artifact that shares data is offered only to its owner.

### Creating and editing

Artifacts are written by agents, so New → Artifact opens an agent session
with a prompt, as do "Edit with agent" on the artifact and "Ask Macro" on
its card. A source view for editing by hand is not proposed here.

The agent has the page read data as the viewer unless someone the artifact
will be shared with cannot open it. When it does ask for an owner approval,
its reply says which database and who cannot open it. It never writes
workspace data into the page's files, where no approval covers it.

A new artifact starts shared with the conversation it was made in. This is
the rule channel agents already follow for anything they create: an item the
agent creates while answering a channel message and links in its reply is
shared with that channel, as the person who asked
(`crates/prompt/src/channel_mention.rs`). Artifacts follow it unchanged. An
artifact made in a private chat with an agent, through macrod or from the
SDK has no channel, so it starts private to its owner. Link sharing starts
off in every case, whatever the team's default.

What that rule does for a document today, and so for an artifact:

- **Level.** The channel gets "Can use", the Comment level, because the
  artifact was made for that conversation to use. A document gets View
  there and a PDF gets Comment (`grant_level` in
  `crates/channels/src/domain/reference_sharing.rs`). Posting never grants
  Edit.
- **Who.** The grant is one row for the channel, checked against the
  caller's channels on each request. People who join later get access and
  people who leave lose it.
- **Existing grants.** A grant the owner already set for that channel is
  kept, not replaced.
- **Attribution.** The share happens only for an item recorded as created by
  the answering bot for the person who asked. A creation recorded under
  another bot or under the user is left unshared. Publishing an artifact has
  to record that activity the same way, on every publish route, or the
  artifact will not be shared.

Sharing with a channel does not widen what the artifact shows. Each
participant still sees only what they can open, and a shared read still
needs the owner's approval, whose dialog names the channel as part of who
will see it.

The title menu gains Remix, which copies the artifact's code and what it
declares into a new one owned by the person who remixed it. Approvals,
data, consents and sharing do not carry over; its own database comes over as
an empty copy of its structure, and its shared reads of that database read
the copy.

The team gallery (a tab of the Artifacts page, `/app/artifacts`, from the
rail, which also lists the person's own artifacts and those shared with
them) lists the artifacts a team's members listed, to open and remix. Listing is the recorded owner's
choice, from the Access tab, and shares the artifact with their team at Can
view when the team had no share of it; unlisting takes back only that share.
So the gallery never shows a teammate something they cannot open, and an
artifact that shares data says so before it is listed.

### Other surfaces

- **Channel messages and mentions:** the generic document card with the
  artifact icon. A live or thumbnail card comes later.
- **Canvas:** the inspector gains Properties beside Scene.
- **Team settings:** one row, "Allow public artifact links", off by default,
  under "Default link sharing" in General. Only team admins and owners see
  it. While it is off, the share dialog disables "Anyone with the link" and
  says a team admin can allow it.
- **Public page:** for a visitor (signed out, or outside the owner's
  organization), the artifact with its name, a Sign in button and no app
  chrome. A member of the owner's organization gets their own view. Data that uses the viewer's access shows "Sign in to see this" in
  its place rather than disappearing, so the layout holds. The footer
  follows the form respond page: a notice that the page was made by a user
  and not by Macro, a warning never to enter passwords, and a "Report this
  page" link.
- **Sidebar rail:** anyone who can open an artifact can pin it to the
  outer rail, where it opens full screen like one of Macro's apps. The pin
  is the person's own and is kept on the server, so it follows them across
  devices. A favorited artifact lives in Drive like any document.
- **Mobile:** the stack already moves versions and scenes into the toolbar
  and title menu on touch. The Access tab is a tab of the share drawer, and
  dialogs become sheets.
- **Embeds on a phone (agreed):** an embedded artifact shows live in the
  document but does not take input there. Tapping it opens the artifact full
  screen, where it is used.

## Relationship to existing features

- **Live questions.** Asking a question of a database already gives a chart
  block in a document. An artifact is the next step up, for several kinds
  of data, a custom layout or interaction. Agents should use the live
  question block when one of its display modes fits.
- **Forms.** A public form collects input from people who are not signed
  in. An artifact does not, for now, so a public page that needs input links
  to or sits beside a form.
- **Routines.** Work that needs the owner's access, on a schedule or an
  event, belongs in a routine the owner owns. An artifact never runs as its
  owner. A routine is also how an artifact shows data from a connected app
  to people without a connection of their own, and a page may ask a
  routine its owner approved to run now. A page calls the viewer's own
  connections directly. See [Data from connected
  apps](#data-from-connected-apps).
- **Canvas inline artifact.** Unchanged. It remains the simple choice for
  visuals drawn on one canvas.
- **`HtmlRenderNode`.** Static HTML inside a document. It is not an artifact
  and gets no runtime.

## Phasing

Each step is useful by itself and ships behind the artifacts feature flag.

1. **Credentials.** The `artifact_id` claim, the `Artifact` attribution, the
   two scopes, and issuing a credential for a person and an artifact.
   Independent of everything else.
2. **Static artifacts.** The document type, immutable versions, files served
   from an origin per artifact, and the frame in the web app, built fresh
   rather than from the open stack. Link sharing starts off, the content
   token names one version, and the frame allows no popups and no
   navigating away.
3. **The runtime.** The SDK built for a browser with a transport to the
   frame, the frame's bridge, viewer consent, and artifacts nested in
   documents with props, and pinning an artifact to the sidebar rail.
   Delivers custom views and living documents.
4. **Its own database.** The `artifacts` table, derived access, row changes
   at "Can use", a channel post granting "Can use", routine code steps that
   reach the owner's connected apps, and routines that feed an artifact's
   database. Delivers internal tools and dashboards over connected apps.
5. **Shared reads.** Running a saved query by id, grants, stored results,
   the owner's approval and the Access tab.
6. **Refresh from a routine.** The routine grant and its approval, the
   refresh routes and their scope list, and `macro.artifact.refresh` in the
   runtime. Delivers dashboards over connected apps that are current
   when opened.
7. **Public links,** once the requirements under [Outside the
   organization](#outside-the-organization) are met.
8. **Gallery and remix** (built), **sends through a review, and agent
   sessions started from a page.**
9. **Connected apps as the viewer.** The person-level connected-app routes
   on the egress's account exchange, the `apps` declaration, consent that
   names the apps, Macro's connect dialog, reads classified by the app's
   annotations, and writes the person makes after Macro's confirmation
   (built). Delivers tools that
   read and write the viewer's own apps, such as starting a Stripe trial
   from a support dashboard. It can ship before sends, and its confirmation
   is the review sends will use.

## Open questions

Known gaps in the code:

- The unfurl service takes no credential and fetches any URL it is given,
  so a page could carry data out through it, and so can a background run
  today (`POST /unfurl/bulk` is a read in every scope). Either the frame
  refuses it for pages or the service learns to refuse scoped credentials.
- The database SQL route runs reads and writes behind one request, so a
  reads-only scope refuses it. A page at "Can view" needs a read-only form
  of it.
- Starting an agent session is refused by both scopes. The exception that
  lets a page start one has to say what the session may do.
- Reviews belong to an agent session and cover email, calendar events and
  imports. A review a page starts has no session to belong to.
- Saved queries cannot be run by id on the server, and database SQL reaches
  every database its caller can open. See [Running a shared
  read](#running-a-shared-read).
- The frame's network policy does not cover every way a page can reach
  out. WebRTC is outside it.
- Databases have no level that changes rows but not structure, so row
  changes at "Can use" go through the artifact. Comment exists on
  databases and allows nothing beyond View. And there are no permissions
  per row. See [Limits of this model](#limits-of-this-model).
- The runtime has no way to tell a page what its viewer may do, so a page
  cannot show a control as unavailable before it is pressed.
- The SDK event stream has no row-change events for databases, so a live
  page refetches on focus and on an interval at first.
- There is no team policy table that can turn a feature or public links off.
- Posting an item's link in a channel shares it whatever the poster's level.
  Artifacts that share data need the owner-only rule there.
- A document's ownership cannot be transferred, and nothing reassigns a
  person's items when they leave a team. A shared read whose approver left
  stays stopped.
- A live question tells a viewer who lacks access that it "no longer
  exists". Artifacts need the honest message, and the question block could
  take it too.
- The open stack lets an agent publish an artifact but not read its files
  back, so "Edit with agent" in a new session cannot see the current source.
- A routine's run cannot name the artifact that asked for it, so neither
  its trace nor the routine's history shows which page started it. See
  [Refresh from a routine](#refresh-from-a-routine).

Data model questions, with the working default for each until it is decided:

- Whether `ai_usage.entity` (a UUID) fits a document id.
- How to count who gains access. It compares the people who can open the
  artifact with the people who can open the database, and both lists include
  channel and team grants that change over time. Default: count at the
  moment of approval and again whenever people are added, and treat the
  number as advice, not a limit.
- What happens to an artifact's database when the artifact is trashed,
  deleted or remixed. Default: the database is kept, as a form's is, and
  access through the artifact ends. The trash dialog says so, because the
  owner may have reports built on it. A remix starts with an empty copy of
  its structure.

Product questions:

- Whether people edit an artifact's source together live, as in a markdown
  document, or each save is a separate version. This doc assumes separate
  saves.
- Whether a person can edit an artifact's source directly, or only through
  an agent.
- What print, export and channel previews show for a live artifact, since a
  thumbnail of live data differs for each viewer.
- Which content domain to use: the open stack reuses the preview gateway's
  zone.
- Whether model calls stay billed to the owner.
- Whether and when the canvas inline artifact moves into this model.
- Whether an artifact a team owns can share data, and as whom.
- Whether shared reads extend beyond databases, to tasks, email or CRM
  records, and who would approve them.
- Whether a signed-out visitor can ever write, and through what.
- Whether a visitor on a public link may ever start a routine's run. The
  gap would hold the cost to one run per gap, but nothing runs for a
  visitor today. Default: visitors may not.
- Whether a routine the page runs may send email or messages. Its owner
  wrote it and approved the gap, but a page then decides when it sends.
  Default: the approval dialog says the routine sends, and nothing refuses
  it.
- Who may answer when an agent shows an artifact in a channel conversation.
  The agent question form needs Edit on the session today; an artifact is
  usable at "Can use".

Connected apps as the viewer, with the working default for each:

- Whether a person can tell a page "don't ask again" for one tool, as an
  agent session's standing approvals do. Default: no, every write is
  confirmed.
- Whether an app's own read-only marks are trusted, or the connector
  catalog can override them per tool. Default: trusted, with overrides
  added when an app's marks are wrong.
- Whether one confirmation can cover a batch of writes, such as trials for
  ten customers. Default: one write per confirmation, as sends batch later.
- Whether a team admin can limit which apps pages may use. Default: no;
  any catalog app the person has connected.
- How the confirmation shows arguments an app describes poorly, such as
  nested objects or ids. Default: the app's input schema titles, with the
  raw JSON one click away.

## Later: Macro UI

Deferred, and not part of the first phases: building artifact pages from
Macro UI components, the app's design system, so an artifact looks and behaves like the
app without the agent inventing or capturing styles.

What was found when this was looked at:

- Macro UI is `apps/web/src/components/ui` (`@ui`): Solid components on
  Kobalte, styled with Tailwind and the theme tokens in `index.css`. It is
  part of the web app, not a package.
- 25 of its 87 source files import app code, mostly small helpers: touch and
  mobile detection, translations, hotkey tokens and toasts. A kit would need
  those components extracted first.
- The components are Solid, so using them directly needs a build step that
  chat and code-mode agents do not have. Custom elements that wrap them
  (`<macro-button>`, `<macro-table source="...">`) would keep a page plain
  HTML. Nothing in the repo defines custom elements yet.
- The live question renderer (`features/database-query`, on Observable Plot)
  could back a chart element bound to a source.

Macro's stylesheet (`/__macro/styles/1.css`, see the architecture's
"Macro's look") is the CSS-only first step: the app's look as classes over
plain HTML, versioned by its URL, with no build step. Components with behavior
(menus, pickers, live tables) are what remains.

Questions for when it is picked up: whether Macro UI is required or the
default (the open stack's main use is replicating a team's own product UI,
which a required kit would rule out), whether a published artifact follows
the newest kit or stays on the one it was published with, and which
components the first kit contains.
