# Artifacts

An artifact is an HTML page an agent published as a Macro document (file type
`artifact`). Behind the `enable-artifacts` flag (on in local and dev web
builds, `VITE_ENABLE_ARTIFACTS` overrides it; the backend is on for everyone
in local stacks and follows PostHog elsewhere). How it works:
[architecture](../architecture/artifacts.md).

## Route

`/app/artifact/<document id>` opens the artifact block. Agents may open it for
the person who prompted them (`macro.ui.open`). With the flag off the block
says artifacts aren't available.

There is no New menu entry: artifacts are created by agents through the SDK
(`macro.artifacts.create`), or by remixing one (below).

`/app/artifacts` is the **Artifacts** page (flag on; Home otherwise): every
artifact the person can open, newest saved first. Its tabs are **All**,
**Yours**, **Shared with you** and, for someone on a team, **Team gallery**
(the artifacts teammates listed), each with its count. Own and shared
artifacts come from the Soup listing narrowed to `artifact` documents (the 200
newest); the team gallery from `GET /artifacts/gallery`. Desktop shows the list
header (title, tabs, New, Search; Tab and the number keys move between tabs)
over cards (a picture of the page, name, owner or "You", updated date, and
for a gallery listing its remix count and version) with **Remix** and
**Open**; a click on the picture opens it too, and Shift+Open opens a new
split. Touch shows the **Artifacts** header, the tabs, a search field and
rows, each led by a small picture: a tap opens one, its **Remix** button
remixes it. The picture is rendered on the server about 30 seconds after
each save, and again once a day while people look at it: the page with its
own database and shared reads, nothing read as a person. Until the first
render, and for someone here only by its public link, the card shows a
placeholder (the artifacts icon). A local stack renders only when the AI
editing worker runs with a browser (`services/ai-editing-worker/AGENTS.md`). New and the empty
state's **Ask an agent** open a new agent conversation. With no artifacts at
all the page says what an artifact is and to ask an agent for one; an empty
tab says what belongs there. It is closed to agents (`macro.ui.open`).

`/app/artifact/<document id>/public` is the public page, outside the flag and
the split layout: the focused shell with no app chrome. A signed-in member of
the owner's organization, or anyone with a grant of their own, is sent on to
`/app/artifact/<document id>`, their own view; everyone else, signed in or
not, stays as a visitor. Opening `/app/artifact/<document id>` as someone only
the public link lets in sends them here. It shows the artifact's name,
**Sign in** when signed out, the current version in the frame (the page gets
only shared reads; everything else says "Sign in to see this"), and a footer ("Made by a Macro user, not by Macro.",
"Never enter passwords on this page.", **Report this page**, which opens a
reason dialog). A page that doesn't serve (link not public, trashed, or the
owner's team doesn't allow public links) says "This page isn't available".
`?preview=true` is the owner's **View as visitor**: the same page, before or
after the link is public, under a "Viewing as a visitor" bar with **Back**.

## In a document

A Markdown document embeds an artifact as a document card whose body is the
live page.

- **Insert:** `/artifact` in the slash menu (Markdown documents only, flag on)
  holds the place with "Choosing an artifact…" and opens **Embed an
  artifact**, a search of documents narrowed to artifacts. Pasting an artifact
  link inserts the embed directly, and an artifact mention's **Convert to
  Embed** turns it into one. If the artifact declares props, each path ends
  with **Properties of <name>**: text, number, an On switch, or the entity
  picker for an entity prop. Cancel leaves the embed without props.
- **Card menu** (editors): **Scene** (a submenu with Main page and the
  version's scenes), **Properties**, **Show title** (off hides the header; the
  menu button then shows on hover, or always on touch), and **Fit height to
  page** after a resize by hand.
- **Height:** the body fits the height the page reports, 320px until it does,
  between 48px and 1600px. Dragging the resize grip fixes the height; Fit
  height to page goes back to fitting.
- **Phone and tablet:** the page shows live but takes no input; tapping it
  opens `/app/artifact/<id>` full screen.
- **No access:** the card says "You don’t have access to this item".
- The settings live in the card's `blockParams` (`scene`, `props` as JSON,
  `title: hidden`); nothing is stored on the server.

## On a canvas

An artifact placed as a reference card on a canvas: the inspector offers
**Show live page**, then **Scene** and **Properties** (**Edit properties**
opens the same dialog). The live page takes input only after **Interact** or a
double-click. The node keeps the scene in `subpath` and the props in `props`.

## What the block shows

- The standard document header: title menu (Versions, Scene, Pin to sidebar
  or Unpin from sidebar, Add to Home or Remove from Home (web only), Remix,
  Rename, Move, Delete; no Copy or Download), the
  permissions badge and Share. When the artifact has its own database,
  Delete's confirmation says the database is kept and access to it through
  the artifact ends.
- On desktop, a version picker (when there are several versions) and a scene
  picker (when the current version has scenes). On touch they are rows of the
  title menu.
- On desktop, **Present** (a header button, and a row of the title menu)
  takes the page full screen with nothing of Macro around it; Esc leaves. It
  shows the version and scene the block shows, and a runtime 2 page reads
  `macro.presenting` while it lasts. Touch, the public page and embeds have
  no Present. A consent, link or access dialog the page asks for leaves full
  screen first.
- An older version shows a banner with Show current, and Restore for editors.
- The page itself is an iframe on `frame.<content host>` (sandbox
  `allow-scripts allow-same-origin`), which holds the page on
  `<document id>.<content host>`. Locally the content host is
  `artifacts.localhost:8086`, served by DSS.
- A page on runtime 2 (the default) calls the SDK as the viewer. The first
  time it asks for Macro data beyond its own database and shared reads, the
  block opens a dialog, "Let this page act as you?", with Allow and Not now;
  an embed shows a bar with Review instead. After Not now the bar stays, with
  Review. Allow is remembered per artifact on the server.
- A page's `openUrl` and Request access open Macro's own confirmation dialog
  before anything happens.

## Remix

Anyone who can open an artifact (not a visitor on its public link) can remix
it from its title menu or the gallery. The remix opens in its place (beside
the Artifacts page on desktop) with a "Remixed into <name>" toast. It is private to
the person who remixed it, named "<name> remix", with the original's files
and an empty copy of its database; its shared reads and refreshes wait for
their approval again.

## Sidebar rail

The rail's Artifacts button (four squares, "Artifacts") sits above the pins
whenever artifacts are on and opens `/app/artifacts`; on touch it is the first
row of that part of the dock's More drawer.

Anyone who can open an artifact can pin it from its title menu (Pin to
sidebar). Pins are kept on the server per person. On desktop they are buttons
on the rail under Macro's apps, below More, showing the artifact's first
letter with its name in the tooltip; on touch they are rows of the dock's More
drawer, after the hidden views. Either opens the artifact full screen. A pin
to an artifact the person can no longer open is not shown.

## On Home

Anyone who can open an artifact can show it live on their own Home: **Add to
Home** in its title menu (desktop and touch, with the scene the block
shows), the house button on its chat card and on each card or row of the
Artifacts page, and **Add widget** under desktop Home's widgets, which opens
the same picker as `/artifact`. Each asks for the props the artifact declares
before adding. Adding one from the Team gallery that someone else owns
remixes it first ("Remixed into <name>") and adds the copy. "Added to Home"
confirms; a seventh says "Home shows at most 6 artifacts. Remove one first."
Widgets are per person and kept on the server; nobody else, and no agent,
adds one for you. They are web only: the native apps show none and offer no
Add to Home.

- **Desktop Home**, under the composer (after Today and the priorities):
  each widget has a header (name; "By <owner>" and **Remix to keep your own
  copy** when it is someone else's; Open, the ↗↙ icon, full screen in the
  focused split; a **…** menu with Move up, Move down and Remove from Home)
  over the live page, as tall as its content up to 480px. **Add widget**
  follows the widgets.
- **Touch Home** (Notifications): a **Widgets** section with a caret at the
  top of the Signal tab, only when the person has widgets; folding it is
  remembered. Pages take no input, stop at 240px, and a tap opens the
  artifact full screen.
- Widgets start after Home has painted, at idle. A page that is refused or
  not ready within 8 seconds collapses to "Couldn't load <name> · Remove".

## Driving it

- The page runs in two nested cross-origin frames: read or click inside it with
  the frame target of the browser tool, not the app's DOM.
- The page cannot open popups, submit forms or navigate away; links that try
  do nothing. That is the sandbox working, not a bug.
- A headless browser may refuse full screen; Present then does nothing. The
  `artifact.present` span records whether the browser entered it.
- The content token in the page URL lasts five minutes and the app renews it
  in place, without reloading the page.
- A page's changes need a click or key press inside the page: a change a page
  makes on a timer is refused with `gesture_required`.
- The page's requests go from the app, not the frame: in the network panel
  they are the app's requests to the gateway with a bearer token, and no
  cookie.
- Share: a link grants View only. People and channels can get Can view, Can
  use or Can edit ("Can use" is the stored Comment level). Only the owner
  manages the link. **Anyone with the link** shows disabled, with "A team admin
  can allow public links in team settings.", until the owner's team turns on
  **Allow public artifact links**. Then choosing it opens a confirmation (a
  sheet on phones) that says people in the organization see what they could
  already open, read-only, that everyone else sees only the page and its
  shared reads, lists each approved read (frozen, kept up to date, or held
  at its current rows), says reads kept up to date stop refreshing while the
  link is public, offers (unchecked) to keep them up to date for visitors
  instead, and offers **View as visitor** (the public page with `?preview=true`, in a new tab); only
  **Make public** sets the link. While it is public, Copy Link copies the
  public page's URL, and approving a shared read starts on Freeze.
- A visitor's token names nobody and is always for the current version: when
  a renewal brings a newer version, the public page reloads the frame on it.
- What the page uses lives in the artifact's Details side panel (the header's
  side panel toggle on desktop, closed by default; the Info button's details
  sheet on touch), in one-line rows with their actions under them:
  - **Your access**, for every viewer: "Acts as you" with **Turn off**, or
    "Doesn’t act as you" with **Allow**, which asks the consent question again.
  - **Data**, when the artifact has its own database or shared reads: "Its
    database" with **Open database** (opens it beside the artifact; Drive
    leaves that database out of its lists, so this is where it opens from),
    then each
    shared read in plain words, when it was updated or that it is frozen, and
    how many people see it. The owner gets Approve (or Review, for a changed
    read), Refresh now and Revoke; everyone else sees what waits for the
    owner, and, once it shares data, that only the owner can share it with new
    people.
  - **Routines**, when the version declares `refresh` (below).

  Approve opens a dialog with a preview of the rows, today's count, Keep up to
  date or Freeze, and how many people can't open the database today. While
  reads or routines wait, the owner sees a bar under the header whose
  **Review** opens the side panel on Data and Routines, and a count on the
  side panel toggle. A database's share dialog lists the artifacts sharing it.
- Team gallery: the owner of an artifact, on a team, sees a **Team gallery**
  card in the share dialog (a tab of the drawer on phones) with a **List in
  your team’s gallery** switch. Listing
  shares the artifact with the team at Can view when the team had no share of
  it (the text says the team then also sees its data, when it has any);
  unlisting takes that share back unless the owner changed it. An owner on no
  team gets no Team gallery card.
- Refreshes: a version that declares `refresh` shows **Routines** in the
  side panel, each with its routine, gap and last run. The owner
  gets Open routine, Approve (Review once the page or the routine changed) and Revoke;
  Approve opens a dialog naming the routine, its apps, whether it costs a
  model call per run, and the gap. A page calling `macro.refresh(name)` runs
  the routine as its owner at most once per gap; a visitor runs nothing.

## In chat

An agent that builds an artifact presents one card, the artifact's: its own
database and the routines that feed or refresh it belong to it, as a form's
database belongs to the form. The card is the page itself, live in the
conversation at the transcript's width and as tall as its content (up to
640px, then it scrolls inside), under a header line: the artifact's name,
when its routines last ran ("Artifact · Refreshed 4:12 PM"; without a
refresh, when the page was updated), **Open beside the conversation** (the
↗↙ icon, which opens it in a new split) and a caret that hides or shows the
page, and, when it is not on the viewer's Home yet, **Add to Home** (the
house icon; web only). A page that asks to act as the viewer shows the consent bar with
Review over itself. Scrolled far away, a page unmounts and keeps its height;
scrolled back, it loads again. On phones and tablets the page takes no
touch input and a tap opens the artifact full screen. A viewer without
access, or an artifact deleted or in the trash, gets the plain reference
card ("Document · You don't have access", "Document · Deleted"). When an agent presents their cards anyway, the
cards widget (`features/dynamic-ui/widgets/Cards.tsx`, through
`agent-cards/primitives/visible-cards.ts`) leaves out a database card for an
artifact's own database and a routine card for one of its refreshes, or for
a routine whose knobs, code or instructions name the artifact or its
database, when the artifact's card is in the same widget. Those cards wait
until the widget's documents are known, so none shows and then disappears;
after three seconds (a failed or offline read) they show anyway.
The database and routines stay in Drive, search and Routines, and open from
the Access card.
