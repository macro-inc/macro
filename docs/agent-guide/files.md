# Files

## Files — `/app/component/documents`

Tabs `Owned` / `Shared` / `Attachments` / `Folders` / `All`; `New` menu; rows show title,
tags, updated time. Clicking a row opens the doc. Above 720px on touch, the file
list stays on the left and the document opens in the right preview; before
selection that preview is empty. Show sidebar opens folders and sub-views in
a sheet without replacing the list.

Shared always excludes files owned by you. Selecting **Created by → Me** therefore
returns no files; selecting Me together with another creator returns only that
other creator's shared files. Clearing the creator selection restores all Shared
results. This applies to restored filters and flat/grouped list requests—not
just client-side row filtering. Cached inserts enforce the same rule before a
refetch, including expanded groups and inactive cached Shared queries. Until
viewer identity is available, document inserts into Shared are rejected.

Files opens **Drive** using the same shell as Tasks, on desktop and touch
devices alike.
The top of Drive's My Files, Recent and Shared lists (not folders) holds the Drive `TutorialRow`, outside the virtualized rows, and the top of Drive's sidebar holds the Docs `TutorialSidebarItem`, followed by Spreadsheets' and Databases' (all from `features/video-tutorials`, each once its video is in the catalog). While Drive's sidebar lists more than Docs, each item is labelled with its Block (**Macro Docs**, **Macro Spreadsheets**, **Macro Databases**) instead of **Watch tutorial**.

The document header's **Copy Share Link** and the Share dialog's **Copy Link**
copy a standalone link to the selected file, not the current browser URL.
Folder paths, list filters, and other open splits are not included.
PDF location links retain the selected page or annotation without unrelated
query parameters from the surrounding view.

`Cmd+F` (`Ctrl+F` off a Mac) in an open PDF opens its find bar. Closing it
(Escape, its close button, `Cmd+F` again) gives the focus back to what had it
when the bar opened, or to what the person clicked while it was open before
coming back to its field. A page takes it back without the PDF moving from
where the search left it, so `Cmd+F` and Page Down reach the PDF again; when
that element is gone, the viewer takes it. This is the channel find
bar's rule (`createFindBarFocus`). On a phone the bar sits as the channel's
does: below the floating top bar (`--mobile-content-inset-top`) and no wider
than the pane, so its close button takes a tap wherever the PDF opened
(Drive, Home, Search).

Supported file/folder/chat moves, trash,
restore, permanent deletion, duplication, and share-policy changes use GraphQL
mutations. Verify moving into a folder and back to root, opening the returned
copy, and updating team/link/channel access on desktop and touch. Call-record
permanent deletion and team sharing also use these mutations. A denied or failed
GraphQL write must not retry through REST or report success; mixed bulk actions
retain successful siblings. Chats can't be duplicated: the copy action skips them,
and a bulk copy that includes one fails before any write. For a GraphQL delete,
check that maintained lists stay hidden through the handoff from the optimistic
overlay to the returned tombstone without issuing another list request. With the
cache disabled, the write's post-commit list reads drive the same handoff.
When a list still shows the deleted row after a minute, its overlay must stay
until the list catches up or unmounts.
Restore immediately after trash and confirm the row
returns without waiting for retained deletion markers to expire, even if the
trash's background refresh failed. Check the same restore from a sibling tab.
A delete sent after the restore request must still hide its row, including
when the restore arrived during the delete's access lookup. Deletion and
restore overlays distinguish entity type as
well as ID, so an unrelated conversation with the same ID remains visible.
Deleting a non-owned item still only removes it from history. Forking a markdown
history version still uses REST because GraphQL duplication copies current content.

**My Files** includes owned databases and
**Shared with me** includes databases shared by other owners. **All files**
also includes accessible databases owned by others. **Search Drive** matches
database names and **Filter → Type → Database** narrows the list. **New →
Database** creates and opens a database from file tabs or the folder overview;
it is absent inside a folder because a new database starts at the root; move
it in afterwards.
Database rows open their database block, including Enter and Open in new split.
Right-click (or long-press) a database for the same entity actions as other
Drive rows: Open in new split, Rename (edit or owner), Favorite, Copy Link,
Copy ID, Share, Move to folder and Remove from folder (owner), and Delete
(owner). **Duplicate** copies a database using its existing database
route. Copy waits for connectivity in the current tab.
The owner can also drag a database or form row onto a folder (a sidebar folder
or a folder row), or pick **Move to folder** from the database page's ⋯ menu or
the form's title menu. A filed database or form appears in that folder's
contents for everyone who can open it, inherits the folder's sharing like a
document, and stays in the file tabs. Verify moving one into a nested folder
shared with another user, that user opening it from the folder, and moving it
back to root, by **Remove from folder** or a drop on the sidebar's **Drive**
row. Each move toasts success once. Drive lists databases and forms from the same
Soup page as files (`databaseFilter` and `formFilter`); a move re-reads that
page once it settles, so the row changes folder after the write's round trip.
Other views' database and form lists are refiled at once and re-read. Deleting a folder trashes the
documents and chats inside it but returns its databases and forms (and those in
its subfolders) to the root, without the sharing the folder passed down; they show
no folder chip, even after a reload, and restoring the folder does not file them
again. Databases have no view history and do not appear in **Recent** or
**Email attachments**; they sort by the page's timestamp like files, and last
under **Last viewed**. Search matches the tab's or folder's databases and
forms by name, the first 500 A to Z, since search indexes neither. **Shared with me** labels a
row shared through a channel (`#name`), a team, or a DM; a direct share has no
label.

An email attachment's Drive copy goes to the Trash within about a minute once
its email is gone (the message deleted at the provider, a draft sent or
discarded, or the inbox disconnected or removed), unless its owner moved it
into a folder, shared it, renamed it, edited it or commented on it. Opening it
does not keep it. It never shows up in
**My Files** on its own, and it expires from the Trash like any other file.
The app has no Trash view, so the document simply leaves **Email
attachments**. Verify by deleting a test message whose attachment was opened,
then checking that the document is in neither **Email attachments** nor
**My Files**, and that its `"deletedAt"` is set.
Drive search leaves email attachments out of its results in **My Files**,
**Shared with me** and **Recent**, and searching **Email attachments** finds
only them; verify by searching an opened attachment's name in **My Files**
and in **Email attachments**. A folder lists, and its search finds, every file
filed in it, email attachments included; there **Email attachments** narrows
the folder to them and the other two Source options list everything. Verify
by moving an opened attachment into a folder and opening the folder.

Above 720px of pane width on touch, Drive keeps its list on the left and opens
selected files in the right preview. Before selection, that preview is empty.
Show sidebar opens sub-view navigation in a left sheet over the list. At every
touch width, this sheet covers floating list controls and app navigation chrome.
At narrow touch widths, selecting a file opens its standalone view. Router middleware
preserves explicit Drive detail routes so folding an open preview can keep its
editor mounted.

On touch, a PDF's toolbar row (page number, markup tools, tabs toggle) starts
below the floating header, so its tools take taps wherever Drive's PDF view
opens (Drive, Home, a CRM item, a Word file's PDF preview): `PdfDetailFrame`
pads by `--mobile-content-inset-top` and zeroes it for the viewer, which would
pad again. Checked by Drive's browser suite (`pdf-detail-frame`).

On touch, an opened image or video sits between the floating header and the
bottom bar wherever it opens (Drive, Home, a CRM item, `/app/image`,
`/app/video`), and the video's comment field takes taps above the bar: the
pinch-zoom image (`ImageContent`) and the phone video review
(`MobileVideoReview`) pad by `--mobile-content-inset-top` and `-bottom` and
zero them inside, so a host never pads for them. Checked by the image block's
browser suite (`touch-pane`) and the video block's (`phone` project).

On touch devices (phones and tablets), the Drive header holds only **Show
sidebar** and the filter-drawer button, like Tasks; tabs and folders are picked
from the sidebar sheet. Opening Files from the mobile dock starts on **Recent**;
explicit tab and folder links keep their destination. The drawer holds Sort (hidden on Recent, where the viewer's own
edit order applies, and hidden on the touch folder tree) and, on tab locations only, the same filter groups as the
desktop **Filter** menu; active selections show a count badge on the trigger
and a `Clear all` action in the drawer. The single-row desktop list header orders the title, Filter, Sort, New, and an
expandable Search icon. A pane too narrow for those actions hides Sort, then
Filter, before New or Search would leave the pane; each comes back once there
is room (`f` opens Filter only while it shows). `Cmd/Ctrl+F` opens the search field. These list-header
controls are desktop-only — search on
touch uses the global search overlay and creation uses the dock's New button.
On a touch device whose Drive
sidebar is off screen, that overview is the nested folder tree — name order,
with a folder search field — rather than a date-sorted list of every folder.
Tap a folder name to open its contents; the expand control reveals child
folders without leaving the overview. Inside a folder, a path under the header
controls lists Folders and each ancestor; choosing one opens it. A docked sidebar keeps
the date-sorted folder list beside the tree. By default the sidebar contains `New file or folder`, `My Files`, `Recent`,
`Shared with me`, collapsible Favorites, a collapsible Databases section
listing every database the viewer owns or has been shared, by name (past ten,
it scrolls within its own height; hidden when there are none), and a
searchable folder hierarchy.
Drag the Favorites, Databases, or Folders heading before or after the unnamed
My Files/Recent/Shared group to change their shared local order. The unnamed group
has no grip or keyboard move control. Reload to verify persistence independently
of other workspaces.
New file/folder and import controls remain pinned.
The Drive sidebar's import card (**Import files**, see
[setup cards](setup-cards.md#import-from-connected-apps)) lists Notion; its
**Import** (or a successful **Connect**) opens a new agent chat beside Drive
that sends "Import my Notion workspace into Macro." (the agent plans with ImportFromNotion, or shows the
Notion connect chip first; a user on a team is first asked whether to share
the import with the team, keep it personal, or let AI decide per page, and a
user without a team gets a personal import without being asked). The plan
call returns within seconds and the agent presents the review card at once:
while planning it shows `Reading Notion: 40 pages, 12 databases`, then every
row with a **Deciding…** badge and `Deciding what to import: 40 of 84
decided` as the decisions fill in, with **Import** disabled until the plan is
ready. The card shows totals (Documents, Databases with rows, Task lists with
tasks, Skipped, Already in Macro), a **Team** / **Only you** badge on every
written row (the owner clicks it to flip it, and a folder flips what is below
it; each database keeps its own reviewed sharing choice), a sharing summary line (without
a team: `N only you — you're not on a team, so nothing is shared`), and a
collapsed **Already in Macro** section linking to copies teammates already
imported and shared, which are not imported again. A database or task-list
row's caret (**Show rows of …**) shows its row count with a few sample row
titles and, for a task list, which Notion columns become status, priority,
due date and assignee. Linked sources outside the selected roots appear as
**Linked from <page title>** dependencies when a selected standalone page refers
to them. External dependencies start unticked with **Link**; tick one to copy
it. An old or missing saved selection never implicitly imports a dependency.
Sources already inside the selection show **Linked from <page title>** and
default to a database copy; an approved task-list choice or exclusion
keeps Notion links in its cards and reports why. Excluding one
keeps a named Notion link in the page; unreadable dependencies show the reason
and cannot be included. The same source is copied once across repeated inline
and linked placements. Each placement becomes an editable database card at its
original position, including in row bodies, with its translated saved view. The text
title column stays first so related-record chips show row names; a row-body
**Page** link appears immediately after it.
Row bodies are checked while importing: a reference to a source absent from the
review stays a named Notion link, with the reason and count in the report.
A missing selected-tab hint uses the first Notion tab. The completed card shows
this choice under **Tab choices**, with the containing page or row named,
when Notion returned more than one tab.
If a selected saved view is unavailable but its database is ready, the card stays
editable on the default view and the report names that approximation. Saved view
names are readable and unique, without source identifiers.
Unsupported filter clauses broaden the view rather than hide source rows; its
name ends in **≈** and the report explains every translation loss using view and property titles, without importer paths.
While reviewing, row and task counts are estimates. The completed card shows
confirmed writes and separates **Needs attention**, **Not imported**, and
**View changes**. **Needs attention** opens with the run error, failed objects,
and any rows written before a database stopped. Expand the other sections for
reasons and affected databases and views. Large reports show totals and label
the samples they display. Hidden Notion columns that stay visible are named in
the view details.
Formula and rollup columns are labelled snapshots. Database sharing is separate
from page sharing; if a personal database's folder or an ancestor has explicit
sharing grants, it uses the owner-only **Notion (personal)** folder and mirrored
subfolder path, with a placement note in the report. Renamed properties and options
warn on resume; values missing from the reserved option schema are omitted and
counted, with the matching method. Structural property changes stop only that
source and leave named Notion links in affected placements. An older interrupted
database without planning facts asks for a re-import. A Personal source stops
before writing rows if its reserved folder gains an explicit sharing grant, with
a sharing-change warning. A resumed run reuses reserved
databases and saved views. Invalid source schemas or missing or inaccessible
destinations leave named links for that source. An incomplete saved-view listing
is retried across attempts. After three consecutive source-specific failures,
the report names the fallback; a successful reservation resets that budget.
The link outcome persists across later plans of the same import generation.
Unexpected errors name the database and follow the same bounded retry policy.
Authentication, rate limits, storage and folder-access failures stop the attempt
without permanently replacing cards with links. A repeatedly timing-out Notion
source counts toward its budget only when another source answers a fresh read
after the failure. Without a healthy peer, it stays retryable until at least
three failed attempts on distinct reviews form a sustained chain spanning
24 hours, with no gap over 12 hours and no successful reservation in between.
A longer gap or a success restarts the chain; redelivering one review never
counts twice. Then the report says the database was imported as a link.
Rate limits never trigger this fallback. Unsupported properties, including buttons,
are named as omitted in the review and report. People assignments that cannot
be matched to Macro users are counted by database and property; matched people
are kept and resume does not count an omission twice.
Cancellation stays cancelled even if an in-flight reservation later returns an
error. A teammate still
creating a shared copy produces a named waiting error; a later import retry
finishes it. Failed cards currently have no resume action, and degraded database
links have no retry/reset action. Partial results point to the report rather
than promising that another plan retries terminal links. **Open full review**
shows the whole plan in a dialog
(a full-height sheet on phones). On phones, plan titles wrap instead of clipping; counts and badges move below
them, with per-row sharing controls still available. **Linked from** wraps below
those controls; notices start collapsed behind their count before the tree. Tap
the notice count to read every warning. Desktop starts the same notices disclosure expanded. **Import …** approves straight from the
card, with no confirmation step. The agent ends that
message with "Should I kick it off?"; when the owner answers yes in chat, it
approves the review itself (a `DecideReview` submit, the card's own approve with the
card's choices), and the card's run state adds **Started by the agent at your
request** ("at the owner's request" for other viewers). A message from anyone
but the owner never approves, and a plan still being made cannot be approved
yet: the agent doesn't offer to start it once it is ready, says to approve it on
the card, and says the plan is ready (with its numbers) when it is. On desktop the run also shows in the corner's
[import tray](setup-cards.md#import-tray) from planning to done. Filter
by tag from the **Filter** menu's Tags submenu; navigating to another tab or folder
clears tag filters. A folder with no files matching the active tag
shows the list's no-match state rather than `This folder is empty`.
Drive omits split-history back/forward buttons in both wide and narrow layouts;
the split close button remains available when multiple splits are open.
Files opened in place from Drive show a return link labeled with their originating
subview (such as `My Files`, `Recent`, or `Shared with me`) or folder name. The text-only
label's font weight matches the file title. The link
restores the originating Drive view.
The `Drive` folder row opens the folder overview. Click a folder name to browse
its contents in the main pane; its separate expand/collapse button reveals child
folders without navigating. With GraphQL caching enabled and membership metadata
hydrated, a never-visited folder can immediately show cached documents, chats,
and subfolders for supported created/modified sorts and filters. Email remains
server-owned: the full mixed GraphQL query still refreshes in the background,
keeps loaded email rows, and owns pagination. A non-email projection with no visible
rows, including when pending deletions hide every cached row, must not show
`This folder is empty` while that initial request is pending or failed. Verify that
loading and transport errors remain visible in this case; releasing a failed deletion
restores cached rows without a refetch.
Verify with a folder-specific GraphQL response delayed, then navigate to another
folder before it completes; neither cached rows nor late results may leak across
folders. The top bar keeps the full folder and file detail
path in one breadcrumb trail. Folder containment uses `/` separators, while the
transition to a file detail and nested detail navigation use the default `>`
separator. Choosing a folder breadcrumb returns to that folder and clears newer
file details. Empty folders show `This folder is empty` and a `Back to Drive`
action that returns to the folder overview. Folder search retains matching
descendants' ancestors and reveals their branches.

`Search Drive` searches the current tab or folder overview; search within a folder
is temporarily hidden, including its Cmd+F shortcut. The sidebar's folder-name
search remains available. Right-click any Drive view, the Drive folder overview,
or a folder at any depth for **Open in new split**, **Open in current split**, and
**Open fullscreen** (when multiple splits are open). Opening a location in a new
split clears search and filters in the destination, leaving the original split
unchanged. Folder menus also offer Favorite/Unfavorite, Mute/Unmute notifications
with the shared timed-mute presets and custom time picker, Duplicate, Copy Link, Copy ID, Share, and
owner-only Rename, Move to folder, and Delete, matching the folder's row menu in the Drive list.
**Duplicate** on a folder (also in its "…" menu and row menu) makes "<name> copy"
beside it (or at the top level without edit access to its parent), copying its
subfolders, documents, tasks, and chats; email threads filed in it stay with the
original. Folders with more than 100 subfolders, documents, and chats can't be
duplicated, and a failed copy leaves nothing behind.
On a device with the local cache, folder moves and removals for documents,
chats, folders, and email can update while offline and sync on reconnect.
Copies appear after the server assigns their IDs.
A folder's Share dialog, when the owner belongs to a team, has Team access
(None, View, Comment, or Edit) without a Link sharing card or Link tab.
Favorites use the same open actions and **Remove from favorites** menu as Tasks.
The **Filter** menu uses the same controls as Tasks: **Type**, searchable **Tags**,
and **Created by** submenus alongside **Files** for Default, All files, and Email
attachments. Options within a group match any selected option; different groups
combine to narrow the results. Created by is hidden while My Files
is restricted to your own files. Recent offers only file-scope filtering.
Created by uses a bounded searchable contact window on desktop and in the mobile
drawer, with Me and persisted selections resolved independently of that window.
Further pages load as the list scrolls; selected and unavailable IDs remain selected,
and Only clears off-page selections in this group without changing other facets.
Partial/offline cache data is labeled rather than treated as an empty directory.
The source stays idle until the creator submenu or drawer section opens.
The desktop Filter trigger shows the number of active filters, matching the
mobile drawer; clearing all filters removes the badge. Use the left checkboxes
(or Space) to combine Type options without closing. Row activation adds and
closes; Shift-click or **Only** selects just one type and stays open, following
[shared multiselect behavior](ui-conventions.md#multiselect-dropdowns). Verify the badge
tracks consecutive checkbox toggles (1 → 2 → 1), including when filter groups refresh
while the menu is open. Desktop filter submenus allow a
250 ms grace period when the mouse crosses the parent menu's padding; entering
the submenu cancels the pending close. While the mouse heads toward an open
submenu, including one that opens to the left, the categories it crosses on the
way do not take over. A category the mouse moves to directly, or rests on for
300 ms, opens in its place. Escape and outside clicks still dismiss immediately.
`Sort files` offers modified, created, and viewed dates, plus **Name**, which
reads A to Z case-insensitively, punctuation before digits before letters and accented letters beside their base letter, with unnamed rows last. A name-sorted page
comes from one Soup query over its own entities, so a folder sorted by Name
lists files, chats, and subfolders without filed email threads; the date sorts
still show them.
Recent uses the viewer's own interaction order and does not offer a sort override.
The New menu and drag/drop uploads target the selected folder. Each New choice is one line: the title beside a muted description, in a wider menu that truncates the description only when the window is narrow. **New → Folder**
and the launcher’s **Folder** action open the folder composer. Enter **Folder name**,
choose **Add tags**, and stage files or nested folders in the large drop area
(or use **Add files** / **Add folder**). Staged items can be removed before
**Create Folder** (Cmd/Ctrl+Enter); nothing uploads until submission. Confirmation
closes the composer immediately while creation and uploads finish in the background.
On touch devices, the folder composer uses the same bottom drawer as Task, with
the name and tags fields; the upload area and file/folder picker buttons are hidden.
Expanding into a split keeps the draft. Creation preserves the current location
and offers an **Open** toast action when finished. On failure, the toast’s **Retry**
action restores the draft, retaining any created folder and only unsuccessful
uploads. Keep a relevant tag-filtered list open to verify that it reads again
after the tags commit and shows the folder. A tag save queued after the folder
is created finishes when connectivity returns.
Close an unused draft without submitting when verifying against hosted dev data. In a folder
opened in its own split or an inline preview, drop files from the computer onto
the empty state or file list, then reopen the folder to verify membership.
Check both one file and multiple files; the nested list drop target must retain
the open folder as the upload destination.
File rows retain
selection and context menus; ordinary folder clicks and Enter browse inside Drive,
while Markdown, code/CSV, image, video, PDF/DOCX, canvas, and unrecognized file
clicks and Enter replace the list with a breadcrumbed detail. Those detail
menus include Duplicate, Rename, Move to folder, and Delete. Code, CSV, image,
video, canvas, PDF, DOCX, and unrecognized files also include Download. PDF
details include Print, and DOCX files include Download DOCX. Markdown details
use the document menu, which already includes Download. Spreadsheets keep the
editor's Import and export menu for Excel and CSV downloads. Choose the current location
breadcrumb to return to the list; choosing an ancestor file drops newer detail
entries. Opening a list row or a sidebar shortcut (a favorite, or an item in the
Databases section) pushes a new one-item detail path; sidebar shortcuts start
from My Files instead of inheriting a previously selected folder, and a new item
opens in the list that holds it (its folder, else My Files). Only navigation
originating inside a detail appends to that path. Only a file opened from a Drive
list names that list as its location (`My Files ›`, `Shared with me ›`, a folder
path); a sidebar shortcut, a call, or a file opened from anywhere else (an email
attachment, a channel, search, a link) shows no location breadcrumb, nor do the
files opened from inside it. Browser
Back and Forward restore the exact path saved with each entry, and renamed files
update in mounted ancestor breadcrumbs without rewriting history. Cmd/Ctrl-clicking a
row toggles selection; Shift-clicking a checkbox selects a range, and Shift+Enter
opens the focused row in a new split.
Deleting a file from its own page leaves it the way Back does, to what its
split showed before it: the list it was opened from, the file before it, or
another page such as Home. When nothing came before it, its split closes if
others are open, so a file Shift-clicked beside My Files leaves one My Files
list, and a lone split shows the list it was opened in. Neither the app's nor
the browser's Back and Forward reopen it in any split (`leaveDeletedEntry`).
Standalone markdown pages on phones keep their existing return destination: the
most recent list, or Home when none precedes the document. Their deletion also
removes the document's route aliases from app and browser history.
Enter and Shift+Enter open the focused row unless a button or link outside the
file rows has focus (the list controller's `element` option): Enter on a tab, a folder, **Filter**,
**Sort**, **New**, **Search Drive**, a tutorial (the row above the files
included) or **Try again** does what a click does, while a row's checkbox a click
left focused still leaves Enter to the list. Moving with the arrows or j/k brings
the keyboard into the list, so Enter then opens the file the highlight landed on. Cmd/Ctrl-clicking a row's folder link or
search hit opens a new tab. Short filtered pages load more results automatically;
a failed page shows a retry action instead of silently stopping. On touch, tabs
switch from the sidebar sheet; on narrow desktop layouts the header keeps a plain
title and navigation goes through the hamburger overlay. Location, search,
filters, expanded folders, list focus, and scroll position are restored when
returning from an opened file.

## Zooming opened images

On a touch device, open an image file (an SVG, PNG, or JPEG) in Drive or as its
own split. It rests at the size it always had: no larger than its own pixels,
and an SVG with only a viewBox fills the pane. Pinch anywhere in the pane, on
the image or beside it: the image grows until it fills the pane, then crops and
pans with one finger, with a glide on release. A zoomed SVG stays sharp, because
the image is laid out at its zoomed size rather than scaled up. One finger on an
unzoomed image does nothing, so taps and the left-edge swipe back still work.
Desktop keeps the plain image.

## Reading unrecognized files

A file Macro has no viewer for reads in place when its content is text: one whose
name has no recognized extension, or a text type such as `.env`, `.ics`, `.vcf`,
or `.dot`. Both `/app/unknown/<id>` (channel attachments, mentions) and the Drive
detail show it read-only through the static Lexical renderer, one literal line
per file line, never as Markdown.

- Upload a file named `notes` containing `# heading` and an indented line. Open
  it from a channel and from Drive: the heading stays literal, the indentation
  stays, and the header keeps Download and Share. Select several lines and copy:
  the copy has no extra blank lines.
- Binary content, empty files, text that is not UTF-8, and files over 1 MB or
  20,000 lines keep **No preview available** with Share and Download. Known
  binary types such as `.zip` never download for this check; legacy Office files
  keep their conversion message.
- `.txt` and other code types open in the code editor instead.

## Downloading files

Open a video, image, code file, canvas, or other uploaded file in Drive. Its
header exposes **Download** on desktop, phone, and tablet. The file menu uses
the same action. Video routes also expose it in their header; channel videos
expose it over the player on hover or keyboard focus (always visible on touch)
and in the expanded viewer. Linked video cards also offer Download in their
preview header without opening the file. An email attachment chip's download
segment saves the attachment under its original name, without filing a Drive
copy, in the browser and in the desktop, iOS and Android apps. It hands off
like the action below but shows no progress, Cancel or Retry.

Right-click a single file row or card in Drive (long-press on touch) for
**Download** without opening the file. It covers uploaded files, Word
documents and PDFs; a PDF saves with its saved markup and comments, or as
stored when that export fails. Notes, canvases and spreadsheets download only
from their open editor.

- Click Download once. The control shows preparation progress when the server
  provides a length, disables repeat clicks, and offers Cancel. Browser users
  proceed directly to browser downloads. Android and iOS binaries with the
  file-export bridge proceed directly to the system save picker.
- In a browser the download shows in the browser's own downloads UI, with no
  toast. The desktop app says **Download started**; **File saved** is reserved
  for a completed native save on Android and iOS. Retry download remains available after a fetch failure.
- On phones and tablets that support system sharing, **Download** opens a menu
  with **Download** and **Share**. Share opens the system share sheet; desktop
  headers keep only Macro's existing Share control for access and links. If a browser's
  user gesture expires during loading, a ready notice asks for another tap on
  Share in the open menu; that tap uses the prepared bytes without another network request.
  No Macro download dialog appears. Cancelling a chooser keeps the file ready
  for another attempt and does not report success.
- Installed iOS binaries without the optional file-export bridge use the system
  share sheet for saving too. After a slow preparation, tap **Save file** to open
  it, then choose Save to Files or another available system action. An email
  attachment chip has no button of its own to tap again, so its **File ready**
  notice carries the **Save file** button. The dedicated
  save picker becomes available when the new native binary ships.
- Change files or close the viewer during preparation: the old request must stop
  and must not save a late response. Close the expanded viewer with Escape and
  confirm focus returns to its opener.

Verification: use an existing video in a channel and Drive. Check both message
and expanded-viewer download actions; compare downloaded bytes, filename, and
extension with the original. Repeat at 390px with touch enabled and at tablet
width. Exercise a failed request, retry, cancellation, and changing selection.
Native save/share dialogs require physical iOS/Android verification in addition
to browser emulation.

## Previews that aren't ready

A file whose content is still `pending` when the viewer's 15-second location
wait ends (a `.docx` whose PDF preview has not been converted, an upload not yet
finalized) shows **The preview isn’t ready yet** instead of a load error: in
the Drive file detail on desktop, and in the document block on touch, where a
`pdf` open stays a block. **Try again** loads the viewer again. A Word document
also offers **Download**, which saves the file rebuilt from its stored parts
(Drive's own DOCX download, so it works in the native apps). While the panel is
open it keeps checking the location for two minutes and shows the preview once
it is ready, or the failed panel below once its content fails, without a
reload.

A file whose content is `failed` (`content.failure` names why:
`password_protected`, `damaged` or `not_word_document`) shows **Can’t preview
this file** in the same places, with one line for the reason and, for a Word
document, **Download** only: no retry would show it, so the location wait stops
at the first failed answer. A `failed` answer without a `failure` is treated as
`pending`. The Word editor shows the same panel instead of opening such a
document. On touch both panels sit under the phone header, with the file's
name and its menu (Share, Rename, Move, Delete). A block's panel on desktop
(the Word editor, `/app/write/<id>`, or the PDF block, opened on its own and
not as a card in a document) puts the same name and
menu in the split's title, read from the document's metadata and access
queries, since the block's own header is not rendered. In Drive's and Home's desktop
file views the header names the file beside either panel, and beside a file
of any type that failed to load, with the same menu (Rename, Move to folder,
Delete; `UnavailableFileMenu`) read the same way. A touch view that shows the
file beside its list (Drive on a tablet) puts the file's icon, name and that
menu, with Share, in its header there.

A PDF whose bytes pdf.js can't read (a damaged file, or another format named
`.pdf`) shows **This PDF couldn’t be displayed.** with **Try again** and
**Download**: in the Drive file view, and in the PDF block (the standalone
`/app/pdf/<id>` view a phone opens), where the block's load answers
`UNREADABLE` instead of throwing to the app's error page. On touch the panel
sits under the phone header. **Download** saves the file as Drive's row menu
does, since there is no open viewer to bake markup and comments in: a `.docx`
previewed as a PDF rebuilt from its stored parts, any other file as stored.

The unzip step (`docx_unzip_handler`) reads a `.docx` upload by its first
bytes. An encrypted compound file, or a legacy Word file (`.doc`, a compound
file with a `WordDocument` stream) whose File Information Block is marked
encrypted, is marked failed as `password_protected`, and a zip or compound
file that can't be opened as `damaged`; neither is converted. Any other
legacy Word file goes through the `.doc` upgrade's conversion (Doc to Docx),
written beside the upload at `{bom}.upgraded[.{trace_id}].docx`: its
object-created event brings it back to the unzip step, which continues as for
any `.docx` upload when it is a Word document, so it opens in the Word editor
and downloads as a `.docx`, and marks it `damaged` otherwise (never another
upgrade). It stays `pending` meanwhile; if the upgrade or PDF conversion fails
in `convert_service` on its final queue receive (`maxReceiveCount = 2`), the
worker best-effort marks the pending `.docx` `failed` as `damaged` (leaving
`ready`, already-failed, and non-`.docx` documents unchanged, and skipping
timeouts and S3, LOK-init, full-disk, OOM, and stop errors; a DB write error
leaves the row `pending` while the message still moves to the DLQ). Any other
upload without Word parts (a legacy `.xls` or `.ppt`, a zip without a Word main
part, or a PDF, RTF, HTML or text file renamed `.docx`) converts as before,
since the conversion opens files by their content, and stays `pending` until
its PDF lands or the worker marks it `damaged` after a qualifying final
conversion failure. Every upload without parts, legacy Word files included, is
kept at
`{owner}/{document_id}/original.docx` in document storage (the upload bucket
expires objects after a day), and **Download** (`/documents/{id}/export`)
serves that copy whenever the document has no parts. Nothing writes
`not_word_document` yet. The Word editor opens such an upload as its PDF
preview: when the export's bytes aren't a Word package (a zip with
`[Content_Types].xml` and `word/` parts, so not a `.doc`, a PDF or a
spreadsheet), it shows the PDF view under its own header instead of the
editor, and its **Download** still saves the original.

A Word document uploaded before originals were kept can have neither parts
nor an original. Once it is more than a day old (the upload bucket's expiry),
the export answers 404 instead of 409, and Drive's Word download fails at once
rather than retrying for 30 seconds. The pending panel asks the export once
for a Word document uploaded more than a day ago (never for a newer one,
whose export the question would build). On that 404 it shows **Can’t preview this file** with
**The original file is no longer available. Upload it again.** and no actions.

Verification: dev's conversions finish in seconds, so make a copy look pending
with a `navigate_page` init script that wraps `fetch` and sets
`content.state = 'pending'` on `/documents/<id>/location_v3` responses whose
`metadata.fileType` is `docx`; for the failed panel set `content.state =
'failed'` and `content.failure` too, or upload a password-protected `.docx`
for a real failed document. @macro.com accounts open `.docx` in the
Word editor; open the PDF preview directly at `/app/mail/<thread>/~/pdf/<docId>`
(desktop) or `/app/pdf/<docId>` (390px with touch).

## Uploading folders

Upload a folder with **Upload folders** in Cmd+K, Drive's **New** menu
(**Upload folder**), or by dropping it on Drive or a folder. A folder may hold up
to 10,000 files and 3 GB; past either limit a toast names the folder and the limit
before anything is read. The app zips the folder without compression, streaming
the picked files from disk, so in a browser memory stays flat however large the
folder is. The desktop and mobile apps still send the zip through the native
HTTP client, which holds it in memory while it uploads.

The upload indicator above the toasts follows one folder through every stage:

- **Preparing &lt;folder&gt;** with a percentage while the files are read and hashed.
- **Uploading &lt;folder&gt;** with a percentage while the zip is sent.
- **Processing &lt;folder&gt;** while the server unpacks it: a spinner until the
  extractor has counted the files, then the share of files stored.
- It ends in a toast: **Uploaded &lt;folder&gt;**; **Uploaded &lt;folder&gt;, but N of
  M files could not be uploaded**; **Failed to upload &lt;folder&gt;**; or, when the
  server cannot say or nothing has changed for longer than the extractor can run
  (16 minutes), **Couldn't confirm that &lt;folder&gt; finished uploading**. It never
  reports a failure just because processing is slow.

The indicator polls the upload's status
(`GET /projects/upload_extract/{request_id}`) as well as listening for the
`bulk_upload` websocket result, so a dropped socket still ends in the true
state. Once a folder is sent, the browser remembers it for the signed-in account
until its end toast shows. After a reload or a crash, and in every other tab of
the same account, whether opened while it processes or already open when it was
sent, the indicator shows **Processing &lt;folder&gt;** and ends in the same
toasts; each tab shows a folder's end once. Signing out keeps the record, and
the folder resumes when that account signs in again; another account never
sees it. A reload while a folder
is still preparing or uploading cancels that upload. A folder sent more than a
day earlier is dropped without a toast, and one still unfinished 90 minutes
after it was sent, past every extractor retry, ends at once in **Couldn't
confirm**.

Verification: the shared headless Chrome runs in Docker and cannot read files on
the host, so feed real folders through a private Playwright Chromium on the same
machine: open **Upload folders**, catch the file chooser and pass the folder's
path to `fileChooser.setFiles`. Check each stage's label and percentage, the
end toast, and the uploaded tree in Drive. To check resuming, reload during
**Processing**, open a second tab of the same account, and keep a tab of that
account open while another sends a folder. Delete the uploaded folders
afterwards.

## Redesigned Drive workspace (`enable-drive-redesign`)

When the `enable-drive-redesign` feature flag is active (defaults on in local
development, off in deployed environments), Drive mounts a rebuilt desktop and
touch workspace via `drive-redesign-entry.tsx` (FE-70) while leaving the
existing workspace intact when the flag is off.

- **Unified browsing**: **My Drive** defaults to **Browse** mode (top-level
  owned folders alongside unfiled files, with **Folders first** ordering) and
  offers a one-click **All files** flat view. **Shared with me** surfaces
  shared folders alongside shared files, and the sidebar splits **My folders**
  from **Shared folders** with drag-and-drop spring-loaded auto-expand and
  hover `+` subfolder creation. While a new subfolder's name saves, its field
  gives way to the folder's pending row, which stays listed under a folder
  search; a name that fails to save brings the field back with the draft.
- **View modes & navigation**: Desktop switches between **List** (with inline
  folder disclosure up to 3 levels deep and **Recent** time buckets) and
  two-band **Grid** (**Folders** + **Files** cards). Drop-target breadcrumbs collapse deep
  trails with an overflow menu and keep **Search** and **Filters** available
  inside folders, with a **Search all of Drive** escape hatch (it widens the
  search to **All files**, every owner's files) and dismissible active filter
  chips. Right-clicking a List row or a Grid card opens the item's actions
  menu (the same Soup entity menu in both layouts); right-clicking the empty
  space around them, outside Trash and Starred, opens the **New** menu's
  choices, creating in the open folder. Inside a folder the header leads with
  a **Back** control (the pane's Back button, named **Up to <parent>**) that
  opens the parent folder, or My Drive from a top-level folder, and ends with
  **Share** and **Copy Share Link** for the open folder; **Share** opens the
  same dialog as its "…" menu, which also has **Copy Link**. A desktop pane
  too narrow for the header's actions drops Share's label, then hides
  **List**, **Grid** and **Sort**, then the **Browse** / **All files** tabs,
  then **Copy Share Link**, then the middle breadcrumbs (leaving My Drive, the
  **Show parent folders** menu and the open folder), before **New**, **Search
  Drive** or **Share** would leave the pane; each comes back once there is
  room. **Search folders** sits in the sidebar header, where Chat's search
  sits: it swaps the sidebar for one flat, ranked list of every folder you own
  or that is shared with you, and Esc or the button brings the sidebar back. A
  folder that shares its name with another shows its parent path, or its
  owner (**My folders** for yours) when it is top-level. Hovering or focusing
  a nested folder shows its full path when the row doesn't show all of it.
  **Search Drive** is the header's.
- **Filter & Ask AI row**: a second row under the header holds **Ask AI**
  (opens an agent chat about the open folder, the Drive tab, or the selected
  items), then a button per filter: **Type**, **People**, **Modified**,
  **Source** and, when tags exist, **Tags** (Recent shows only **Source**).
  Each opens the menu the app's shared filter menu shows for that filter
  (searchable pickers for **People** and **Tags**), turns into a pill naming
  its value with a × once set, and **Clear all** follows the buttons; `f`
  opens the first one. On **Shared with me** the row adds an **All** /
  **Shared directly** / **Team & Channels** switcher before the buttons. Soup filters the listed
  documents, databases and forms on the server; folders and text-search
  results are sorted into a source once their provenance arrives. **All**
  lists **Shared directly** and **Team & Channels** as two sections, each
  read from its own server-filtered page with its own **Load more** (desktop
  List and Grid, and touch); a search in **All** lists one feed sorted into
  the same sections. Each row has a badge naming how it reached the viewer.
- **Inline editing, Trash, & Undo**: There is no Quick Look or inspector
  pane; open an item to preview it. `Cmd/Ctrl+Shift+N` creates folders
  inline, `F2` renames inline (selecting only the filename stem before the
  extension). A rename or new folder that fails to save keeps its field open
  with the typed name: Enter retries, Escape cancels. One that fails after
  Drive moved to another tab or folder, or after its field went away, closes. **Move**, **Rename**, and
  **Move to Trash** record entries in an undo stack (`Cmd/Ctrl+Z` or toast
  **Undo**). **Starred** (`/app/drive/starred`) lists favorited items. **Trash**
  (`/app/drive/trash`) supports one-click **Restore**, **Delete forever**, and
  **Empty Trash**, plus a sidebar Trash drop target. It lists trashed documents,
  folders and chats; a trashed database or form comes back only through the
  move's **Undo** for now.
- **Touch / mobile**: Phone and tablet devices get a dedicated floating header
  with location title, expandable folder-scoped search, List/Grid toggle,
  universal Sort & Filter drawer (available inside folders), a **Back**
  control and an icon-only **Share** inside a folder, scrollable touch
  breadcrumbs, 44px+ rows/cards, and bottom item action sheets with inline
  rename. While a rename saves, its Cancel and Save are disabled; a save that
  fails returns to the form with the typed name, and dismissing the sheet drops
  the rename, so it opens on its actions next time.

Verify persistence on a seeded local stack with `enable-drive-redesign` on and off.

## Project folders (`enable-project-folders`)

When `enable-project-folders` (`VITE_ENABLE_PROJECT_FOLDERS`) is enabled, every
native Project (`initiative`) owns a 1:1 backing Drive folder (`"Project".initiative_id`):

- **Projects in Drive**: Projects appear in Drive's sidebar, List, Grid, Type
  filter (`Project`), and Move-to picker with their linked project icon and
  custom appearance, and can nest inside Drive folders (or other projects).
  Opening a project in Drive keeps Drive's sidebar and breadcrumbs intact and
  exposes an inline **Files | Tasks | Overview** switcher plus **Open in
  Projects**. **New → Project** opens the project composer pre-placed in the
  current folder.
- **Canonical sharing & deletion**: Sharing a project-backed folder opens the
  project's canonical Share modal (collaborators, team share, channels, and
  inheritance). Backing folders cannot be duplicated or dragged to Trash;
  deleting a project explicitly moves direct files and subfolders up to the
  project's parent folder and preserves its tasks.
- **Per-item inheritance restriction**: Any item filed inside a folder or
  project shows a **Parent access** card in the Share modal: **Inheriting
  access from [parent]** or **Custom access**. The item's owner can click
  **Stop inheriting** (`setEntityAccessInheritance`) to exclude a document or
  subfolder from inheriting parent grants (removing inherited grants while
  preserving direct shares) or **Restore inheritance** later; others see that
  only the owner can change it.
- **Flag-off isolation**: With `enable-project-folders` off, backing folders
  are filtered out of Drive's sidebar, folder listings, and Move-to picker so
  legacy behavior is unchanged.
