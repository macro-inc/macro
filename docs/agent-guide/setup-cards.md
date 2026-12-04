# Setup and import cards

## Import from connected apps

The Drive, Tasks, and Customers sidebars end with an import card (the
Chat sidebar's Slack card is the same component under the Slack import gates;
see [channels](channels.md#imported-slack-history)):
overlapping provider logos, a two-line pitch, and **Import files**, **Import
tasks**, or **Import customers**. Customers shows it only to team members.
**Dismiss import files** (or tasks, customers) hides that card for good. See
[Dismissing cards](#dismissing-cards).

The button opens a dialog listing that category's apps (Files: Notion, Google
Drive, Dropbox, OneDrive, Box, Confluence; Tasks: Linear, Jira, Asana, ClickUp,
GitHub, Trello, monday.com; Customers: HubSpot, Attio, Salesforce, Close,
Airtable). A disconnected row offers **Connect** (`Connect <App>`). Connecting follows the
server's answer: a consent page in a new tab (the row flips to connected when
the app regains focus) or the embedded connect dialog inside the import dialog.
GitHub links the Macro GitHub account. A connected row shows a check and, when
the server says its connection can be imported from (`importAvailable`),
**Import** (`Import from <App>`). The ClickUp row shows only while the
`enable-clickup-import` flag is on for the user, and the Attio row only while
`enable-attio-import` is (both off by default, dev included).

- Every **Import** closes the dialog and opens an agent chat beside the current
  view with an unsent prompt. Notion, Linear, Jira and ClickUp open workspace
  importers (`ImportFromNotion`, `ImportFromLinear`, `ImportFromJira`,
  `ImportFromClickup`) with “Import my
  <Provider> workspace into Macro.” They read only, ask who should see the import
  when needed, and present a review before creating anything. HubSpot opens
  the CRM importer (`ImportFromHubspot`) with “Import my HubSpot CRM into
  Macro.”: its review lists deal pipelines, companies, contacts and deals, with
  owners matched to teammates and counted losses (deals without a company,
  unsupported currencies, personal-provider domains) in the totals, and no
  sharing choice, since CRM records belong to the team. Attio opens the same
  importer (`ImportFromAttio`) with “Import my Attio CRM into Macro.”, read
  through Attio's REST API on the user's Attio connection: companies, people, and deals in one
  "Attio deals" pipeline (deals only when the workspace turned them on).
  Connecting Attio goes through Pipedream (or Macro Connect where that rollout
  is on for the user), but only a Pipedream connection offers Import: the
  import checks it still reads the same Attio account before staging, and a
  Macro Connect grant names no account. An Attio connection made through
  Attio's own MCP server before that shows as a custom server and does not
  count for Attio. Asana opens the
  workspace importer (`ImportFromAsana`) the same way only for users with
  `enable-asana-import` on (off everywhere, dev included); for everyone else
  its row stays an agent-led import through Asana's connector tools. With the
  `enable-google-drive-import` flag on, Google Drive opens the
  Drive importer (`ImportFromGoogleDrive`) with “Import my Google Drive into
  Macro.”: its review lists My Drive's folders, Docs and files under one
  Google Drive folder, with skipped items counted (files over 50 MB or
  without a size, items whose owner turned off downloads, shortcuts, Forms and
  other Google types, file types Macro cannot store), the size to download, and
  no sharing choice, since everything is imported privately into folders no
  one else can reach (a shared or link-shared destination gets a private folder
  of the same name); a Doc, Sheet or Slides deck Google will not export (over
  10 MB) or an item moved to Drive's trash after planning fails on its row;
  with it off, Google Drive is an agent-led import like Dropbox. Other connectors list
  candidates and ask which ones to create. No importer writes to its source.
- The shared review identifies its source, shows task/project totals for issue
  trackers, and lets the owner exclude objects and change sharing. On phones,
  **Open full review** uses the existing full-height sheet. Approve on the card,
  or say yes and let the agent submit it with `DecideReview`; planning must be ready.
  To include a skipped Notion page, tick its checkbox to change it to **Copy**.
  To retry a previously skipped page in a fresh review, ask to import its
  Notion link as a workspace root and approve the resulting plan.
  For Notion, items marked **Needs you** cannot be selected for automatic import.
  The completed report shows their reasons in an open **Needs you** section
  apart from items left out in review. Stop affects the selected source only,
  and completed copies stay in Macro.
  For reviewed Notion, Linear, Jira, Asana and ClickUp imports, delete a completed copy,
  then plan and approve again: it creates a new copy rather than linking the
  deleted one or restoring trash. Verify this for the original importer, a
  teammate's shared copy, and a personal copy. Deleting the Notion root folder
  permits its deleted contents to be imported into a fresh root; re-importing
  an active copy still reuses it. A teammate's active write keeps its claim.
  A personal verdict keeps a replacement personal even when the deleted target
  was a team copy. A finished copy deleted during a resumed write is reported
  for replanning while unrelated objects continue.
  If a linked data source disappears after planning, plan and approve again to
  choose its database or task-list format; the old review cannot guess a new shape.

Personal choices create owner-only copies. Personal tasks omit teammate
assignees because assignment grants access; the import report lists the omitted
assignee count. For Notion, when an old destination
folder was explicitly shared, personal copies go into the matching path under
**Notion (personal)**. The import report lists each relocation; the old shared
folder stays as it is. A later shared plan uses a separate shared folder when
reusing the old folder would expose personal contents, and the report explains
that separation.

In a Notion workspace import, links between imported pages and databases open
the matching Macro copy once both writes have finished. Links to pages left
out of the import, inaccessible targets, and unresolved block anchors keep
their original URLs. Imported pages keep their Notion creation and
last-edited dates.

- Files also offers **Upload files** and **Upload a folder** (Drive's own
  uploads), and Customers offers **Upload a CSV** (the existing CSV import).
  Each closes the dialog first.

`src/features/connector-import/browser-test/` exercises the connect and
handoff paths without a backend.

### Import tray

On desktop, signed in, every Notion, Linear, Jira, Asana, ClickUp, HubSpot, Google Drive and Slack import run also
shows in the bottom-right corner, above upload progress (`src/features/import-jobs`,
mounted in `ToastRegion`). A pill (`2 imports`, with an overall progress ring
while something is moving) toggles the list (**Hide imports** / **Show imports**); each row names the
source and its phase: `Scanning 120 pages` (Linear, Jira and ClickUp: `Reading N
issues`, Asana: `Reading N tasks`, HubSpot: `Reading N records`, Google Drive:
`Reading N files`, Slack:
`Finding channels`), `Deciding on N items`, `Waiting for your
approval`, `Importing 31 of 124` with a percentage, then `Imported`, `Import
failed` (or a short reason from the run's failure kind, such as `Failed:
Notion access lost`, or for Google Drive `Failed: daily Google Drive quota used up`) or `Import cancelled`. **Open the <Source> import** opens the agent
session presenting the review, once one does; Slack rows have no session.
A failed row offers **Reconnect <Source>** when the connection was revoked,
expired or unusable, and **View details** (its review) otherwise; a partly
failed import reads `Imported with N problems` (`Imported with some problems` until its report counts them), and one that wrote nothing reads `Nothing imported`. A finished or cancelled
run leaves after about five seconds; a failed one stays until **Dismiss the
<Source> import** or a week; a partly failed one stays until dismissed; a
plan waiting for approval stays for an hour after its last change.
Dismissals are kept per user on the device, and dismissing a failed review in
the thread dismisses its run's tray entry too. Phones
never show the tray. It reads `/import/state` (polling only while something
is running, otherwise on `import_updated` pushes) and each listed workspace
run's `/import/workspaces/{source}` report. `src/features/import-jobs/browser-test/`
covers scanning, writing, done, failure, collapse and dismissal without a
backend.

The connector browser fixture uses in-memory connection responses. Desktop
and 390-pixel viewport captures show the connected Linear/Jira actions:

![Task import dialog with Linear and Jira connected on desktop](media/imports/linear-jira-desktop.png)

![Task import dialog with Linear and Jira connected at phone width](media/imports/linear-jira-phone.png)

## Sidebar setup cards

The same flag puts a dismissible card (`src/features/sidebar-promotion`) at
the bottom of three more sidebars. On desktop every card, import cards
included, uses the email message card's surface (`ComposerSurface`). Calendar's
card sits above **Settings**, outside the scrolling list.

- **Home** (desktop): "Make Macro your home base". **Connect tools** opens
  Settings → Connections; **Invite team** opens Settings → Team. **Invite
  team** is hidden for members of a team that limits invites to admins
  (Settings → Team would offer nothing to do).
- **Calendar**: "Connect more calendars", shown only with multi-inbox enabled.
  While a connected account needs attention the card names it instead, in the
  calendar view's and the toast's words, and its button goes straight to that
  account's consent at its provider, without the chooser, like the calendar
  settings menu: **Enable calendar** with **Turn on
  calendar** for calendar access never granted (or turned off), **Calendar
  stopped syncing** with **Reconnect calendar** for one that lost its access
  (shown even after the card was dismissed), and **Reconnect calendar** for an
  expired grant, with or without calendar access. Otherwise **Connect a
  calendar** adds another account (mail and calendar, like **Connect another
  account**; plans without multi-inbox see the paywall) through the provider
  chooser, which offers Google, and Microsoft when the server offers this user
  Outlook. The pitch names no provider; the card shows the Google Calendar
  logo, joined by Outlook's while Outlook is offered. The card hides once two
  accounts have working calendar access.
- **Pull requests**: "Bring in more repositories". Without a linked GitHub
  account the button is **Connect GitHub**; with an expired link it is
  **Reconnect GitHub** (the same reauthentication as Settings → GitHub). Once
  linked it is **Add repositories**, which opens the GitHub App install page
  (`/github/install-sync`) in a new tab, where GitHub asks which orgs and
  repositories to grant.

`src/features/sidebar-promotion/browser-test/` renders all three cards.

## Suggested routines

With `enable-routine-suggestions` on, the
Email, Calendar, Tasks, Drive, Customers, Chat, Calls and Reviews
sidebars start with a suggestions card while the scheduler has suggestions for
that area; it never shows on touch devices. The Agents surface has
suggestions, but the desktop Agents sidebar (`DesktopAgentsSidebar`) doesn't
mount the card; only the touch one does, where it stays hidden. In every
sidebar it sits 1rem (`--sidebar-content-inset`) under New and 1.5rem
(`--sidebar-section-gap`) above what follows, as the first child of a default
`ViewSidebar.Content` places it; a sidebar laid out otherwise (Calendar, Chat)
pads the card (padding, which its collapse animates, not margin) to match.
The card shows up to three different routine icons overlapping (each
routine's other area besides the sidebar's, Agents aside, else Calendar for a scheduled one), **N routines for
you**, the suggestions' names, and a caret, framed like the Email sidebar's
**Accounts** card. Clicking it opens **Routines for <area>**: a two-column
grid of cards, with **For you** and **Templates** tabs (each with a count)
when the area has both AI's picks and Macro's templates. Each card has the
area icon, **For you** (violet), **Draft** or **Template** badges, the name,
what it does as the routine page's knob sentence (underlined values change in
place before turning it on; without code steps it reads as a summary), its
trigger → first step, and below a divider AI's reason or **From Macro** beside
**Turn on** (AI's catalog picks) or a quiet **Review →** / **Use →** label,
or **Enabled** once on. Long names and reasons wrap.
The whole card is one button (hover tint, focus ring around the card, Enter
and Space). While AI's suggestions are still arriving (they come one by one),
the footer says **Finding more for you…** and the grid refreshes every 2
seconds.

- Clicking the card opens New routine filled in, unsaved: `Review <name>` for
  a routine AI drafted, `Start a routine from <name>` for Macro's templates,
  `Edit <name> before turning it on` for AI's picks. Once a card is on it is
  `Open <name>` and opens the routine.
- **Turn on** (`Turn on <name>`, AI's catalog picks) saves the routine in one
  click with the values on the card, switched on and pointing back at its
  suggestion; the card then shows an **Enabled** badge and its values read as
  plain text. Turn on, the underlined values and **×** sit above the
  card's own target, so clicking them does only that.
- The card's **×** on hover (`Not interested in <name>`) dismisses it at once
  in every area's list and the Routines page; it isn't suggested again.
- **All routines** opens the Routines page.
- The sidebar card's close button (`Hide suggestions in <area>`, the ghost
  close the other sidebar cards use) replaces its caret on hover or keyboard
  focus. It hides the card for that area and shows the toast **Routine
  suggestions hidden in <area>**, **Find them any time in Routines ›
  Discover.**, with **Undo**. Undo brings the card back. Only when the toast closes without Undo (or the page goes
  away first) is the dismissal stored (`routine-suggestions:<area>`), so it
  holds on every device.

The Routines page's row above the list and its **Discover** tab are in
[navigation](navigation.md#routines).

## Dismissing cards

Every card (import, Slack, and setup) has a close button. Dismissing is
permanent and per account: `POST /onboarding/prompts/<id>/dismiss` stores it
server-side, so the card stays gone on every device and browser. If
`GET /onboarding/prompts` fails, the browser's own record of dismissals is
used. Ids are `import:<files|tasks|crm|channels>`, `home-setup`,
`calendar-accounts` (`calendar-accounts:stopped` for a calendar that stopped
syncing), and `pull-request-repositories`. Account deletion removes
them.

## Rendering on view switches

A card renders in the same frame as its sidebar. Each card remembers, per
account and in local storage (`sidebar-promotion:last-known:v1:*`), whether
it was last shown and the data behind its buttons (calendar account, GitHub
status, invite access). While feature flags, `GET /onboarding/prompts`, or the
host's queries load, the card shows that remembered state: a shown card
appears at once, and a hidden one never flashes. With nothing remembered
(first visit on a browser) it stays hidden until everything has loaded. The
one stale case is a card dismissed on another device since this browser last
loaded: it shows until the dismissal list arrives, then hides. The app loads
the dismissal list once at startup without retrying, and cards reuse that
answer (or its failure) instead of refetching when a view opens. Against a
backend without `/onboarding/prompts` (the shared dev backend before this
endpoint deploys), the list 404s and cards fall back to the browser's record.
The import dialog's code loads on first open (fetched ahead when the pointer
or focus reaches the card).
