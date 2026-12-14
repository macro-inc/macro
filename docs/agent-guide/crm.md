# Customers (CRM)

On touch, CRM lists fill their pane behind floating filter controls and a list-local top fade. Activity controls stack below the main navigation pills; their combined measured height clears the first row.

## Customers (CRM) — `/app/companies`

Desktop navigation docks above 720px and overlays at narrower widths. On wide
touch, the selected list or pipeline stays left of the empty or selected record,
item, or settings preview. Show sidebar leads the list's filter pills and opens
sub-view navigation in a sheet; selecting a destination dismisses it. Narrow
touch navigation is unchanged.
Its **New** menu creates a **Company**, a **Contact**, or a **Pipeline** (Pipeline
only when pipelines are enabled). The new-pipeline dialog's type menu
(**Companies**, **Contacts**, **Generic**) shows the same icon, title and
one-line description rows, with a check on the selected type. The
**Records** section lists **Companies**, **People**, **Sales Tasks**, **Sales Email**,
**Sales Notes**, and **Sales Calls**, in that order; Pipelines and
Lists follow. Record-detail tabs keep their unprefixed names.
A sidebar pipeline's right-click menu (also Shift+F10 or the context-menu key
on the focused row) is the shared context menu with **Open in new split**,
**Open in new tab** (desktop app), **Rename** (editors), **Copy Link**,
**Share** (the header's share dialog) and **Trash pipeline** (owner, with the
header's confirmation); Shift-click opens the pipeline in a new split. A plain
click on a pipeline another split already shows brings that split up and
focuses it (`focusShownPipeline`) instead of opening a second copy. On a
phone, a long press on a pipeline's tab or its sidebar row opens the same
actions, without the split ones, in an action sheet.
There are no built-in company views or Board/List layout. Companies and People
are plain soup lists with the shared pagination. Existing personal/team saved
views stay in the toolbar's Views menu.
The Companies list starts with the Customers `TutorialRow` (from `features/video-tutorials`) once that video is in its catalog; it sits outside the virtualized rows. Its buttons carry `data-owns-enter`, as every tutorial entry's do, so Enter on one plays or dismisses the tutorial instead of opening the selected company.

Opening a company or contact row in Companies or People clears its blue unread
dot, including desktop preview activation, keyboard opening, and phone navigation.
The read is saved in the background; a failed request restores the dot so opening
it again can retry. Marking read does not mark the notification done.

Records lists Sales Tasks, Sales Email, Sales Notes and Sales Calls beside Companies
and People. Members with CRM access receive its task-composer preset. Members
whose access is proven get the Customer / Contact pill when creating tasks, and
empty **Companies** and **Contacts** rows in every task's, project's and email
thread's Properties panel (see the Tasks guide); neither shows, set or not, while the
access check is pending, after it fails, or to anyone else, and the same holds
for a document's Companies and Contacts (see the Documents guide). Global task creation uses the standard
composer; record-level New task still associates the new task with that record.
Task creation opens immediately from the focused pane's registered preset,
without fetching record details. Contact company prefills use already-loaded
details. Focus or record changes do not reset an open composer; reopen to use the new
context. If an embedded record shows a loading error, global task creation still
targets the selected record until you close its details.

The selected Customers list is stored on the pane as `sN.crm.tab`. People uses
`people`, activity tabs use `tasks`, `email`, `notes`, or `calls`, a list uses
`list:<uuid>`, and hidden companies use `hidden`. Companies is the default and
omits the key. A pipeline has its own path, `/app/companies/pipeline/<uuid>`;
older `sN.crm.tab=pipeline:<uuid>` URLs and shared `crmView` links that show a
pipeline redirect there. Choosing Companies, People, an activity tab, a pipeline,
or a list updates the URL, and browser Back and Forward restore it. The tabs share
one list selection, so moving to another tab or between Visible and Archived
clears it and its selection toolbar. The selection lives on the split and outlasts
Customers, so Customers also clears it when it mounts and when it closes.
Ordinary sidebar and Go To navigation also resumes Customers' last location and
captured entry state within the current account session, including an open
pipeline or record. Direct links and new-split actions keep their requested
destination; reload and account changes clear the remembered location.

The activity tabs show CRM-linked content, not the whole app: Sales Tasks and
Sales Calls require a Companies or Contacts reference; Sales Notes are linked Markdown
documents (excluding tasks, snippets, and skills); Sales Email is your own mailbox's
threads with CRM company domains or contact addresses. Lists page as you scroll.
Empty CRM scope never falls back to all content. Activity loads directly with a
server-resolved scope; it does not fetch every company and contact first. Hidden
companies and contacts stay excluded even for admins. A loading failure offers
**Try again**. Sales Tasks has **New task**, which opens the task composer. Choose a CRM
association with its **Customer / Contact** pill when creating a task from this feed.
Opening Task through the global Create menu while Customers is focused uses the
same preset. With an embedded company or contact detail open, global Create
prefills the current breadcrumb record; a contact also includes its company.
Closing the detail returns global Create to the unassociated CRM preset.

Empty collection and record lists fill the available height with a horizontally
centered illustration, guidance, and a relevant creation action, raised toward
the toolbar rather than vertically centered. Search-empty states use a
different illustration and **Clear search**, not a creation prompt. Initial list
failures offer **Try again**; failed continuation pages retain existing rows.
Loading uses list skeletons while search and header actions remain available.
On desktop, each workspace activity view keeps its title, **New**, and expandable
**Search** in one header row, including when empty or loading. Command-F expands
and focuses Search; Escape leaves it with the query kept, and Close clears and
closes it. Phone activity views keep the
search field and filter controls below the CRM navigation tabs and put
**+ Task**, **+ Email**, **+ Note**, or **+ Call** in the floating action
above the dock (without duplicating it in the header). Record-detail
tabs retain their own section toolbar.

Activity rows show stored Companies and Contacts reference pills in the shared
Soup row. Click a pill to open its record; Shift-click opens a new split without
opening the parent item. The first two references appear inline; **+N** opens
the remainder, and Shift opens one of its rows in a new split too. A record
already open in another split is focused instead of opened again, from a pill or
from **+N**. Email matches still determine feed membership, but an address or
domain match without a stored property does not add a display pill. The row
uses shared property previews rather than a separate association lookup.
Verify these interactions at desktop and phone widths.
Sales Tasks use the normal Tasks filters (status, priority, assignee, creator,
and tags), sorting and grouping, with list/board/tree/Gantt layouts when enabled. Touch
uses the normal list and filter drawer. The default is open tasks grouped by date.
Sales Email exposes the normal read/done, attachment, calendar and tag filters. Sales
Notes has creator/tag filters and Sales Calls has audience/tag filters. Sales Notes' creator chooser
uses bounded contact pages in the desktop submenu and mobile drawer; Me and
persisted/unknown selections are independent of the suggestion pages. Further
pages list below the earlier ones as the end scrolls into view, and Only affects creators without clearing other
facets or the fixed CRM association.
Sales Email, Sales Notes and Sales Calls support
last-updated/created/viewed sorting, newest/oldest direction, and date/none grouping.
Sales Email defaults to last-update date groups; Sales Notes and Sales Calls start ungrouped. Date
headings use the selected sort field and viewer-local time. Filter controls share one
desktop header; touch puts filters, sorting and grouping in a drawer beside search.
Each activity keeps its own settings, independent of the normal app views.
Clear filters removes only refinements, never the fixed CRM restriction. Verify
switching away and back preserves the filter, sorting and grouping choices, that
changing a filter starts a fresh query, and that local-only attachment/audience
filters continue through pages with no visible rows. Stored association pills remain
inline, and record-detail controls remain unchanged.

Verify activity loading with a CRM containing thousands of companies and
contacts, not only an empty fixture. Opening a tab must settle without repeated
requests; switching tabs must preserve filtering and scrolling must load older
matching items. A frontend preview still needs the Soup/email SQL optimizations
deployed on its backend to verify large-scope request performance.

Record-level **New task** also prefills the current record.
**Add property** can reveal Status or another supported property.

For property privacy checks, use a throwaway shared person and task with personal
text and multi-select fields plus a team field. In separate owner and teammate
sessions, verify that only the owner receives the personal fields in Properties;
the teammate sees the team field and can edit it with record edit access. Personal
fields must be absent from the teammate's property lists, including their names,
values, and edit controls. Verify denied mutations at the service boundary as well.

Companies lists every visible company, ungrouped, with a Last Interaction
column.

Narrow Companies and People rows (phones and narrow panes) use the shared
narrow row plus a second line from `CrmListRow`'s `narrowDetail`: a person's
company, else an email the name doesn't already show (`contactRowDetail`); a
company's primary domain unless the name is that domain (`companyRowDetail`).
A row with nothing to add stays one line. Wide rows show the email or primary
domain beside the name instead, in only the room the name leaves, so a short
name stays whole and a long one is cut only once its email or domain is gone.

Automatic company names resolve once per domain from the website's site-name metadata or cleaned page title, falling back to the primary domain when none resolves; existing directory names stay as stored, and renaming writes the team's own company name. Names and descriptions are stored with HTML codes such as `&amp;` decoded and whitespace collapsed; a one-off migration decoded the older ones that carried codes. Company icons use the logo resolved for the primary (earliest-created) domain across lists, record headers, mentions and pickers, on desktop and phone. The shared icon reserves its existing size and shows the building while loading, when no logo exists or when loading fails. Automatic images load through the authenticated image proxy (`proxyImageUrl`, sent with the session cookie on the web and fetched natively in the apps), never the unfurl proxy, which the gateway closes; when a logo host sends no image type (or a generic one), the proxy serves the raster type the image's first bytes show. Press the header logo to upload or replace a PNG, JPEG, WebP or GIF (up to 2 MiB), or reset to automatic. The custom image overrides the primary domain logo for the team. Like rename, anyone who can edit the company can change it. `PUT /crm/companies/{id}/logo` accepts `source: "file"` with `fileId`, `source: "public_url"` with `url`, or `source: "automatic"`. `SetCompanyLogo` and SDK `company.setLogo(image)`, `setLogoFromUrl(url)` and `resetLogo()` use the same domain service. Both uploaded files and public URL imports validate decoded raster bytes up to 2 MiB and copy the verified bytes into a new caller-owned static file; public URL imports pass through the image proxy's safe fetcher with the internal API key. A scoped run (`no_send`, `artifact_use`, any agent-session scope) is refused `public_url` with 403, since the fetch would carry data to a host it names; its uploads and resets still save. File IDs and effective URLs travel only in authorized company projections, including search and the normal GraphQL cache; shared-pipeline previews for denied CRM viewers carry neither. Bytes use the unguessable static-image URL model of channel/profile pictures. Merges retain the surviving company's logo override (including an absent override), following the existing company-name rule.

Deals are pipeline entries. Legacy company deal fields (system Stage, Owner,
Revenue and team single-select Deal Stage) are hidden unconditionally from
company property reads and company definition listings while remaining frozen
to writes; stored values stay in place on the company so restore can copy any
mappable deal on an archived company into the team's **Company deals** pipeline
atomically with visibility and email eligibility (an archived company whose
only legacy value is an unmapped system Stage restores without a copy, and that
Stage value stays hidden from company property reads). Verify restore refreshes the open
Properties panel and pipeline list. The Customer and Last
Interaction column headers sort: the first click sorts by name A to Z or by
newest interaction, and the next click reverses it. The arrow points up for
ascending order (A to Z, oldest interaction first) and down for descending
order (Z to A, newest first), matching the Sort menu icons. Only
the sorted column shows its arrow; another sortable header shows it on hover
or keyboard focus. Enter on a header reached by keyboard sorts like Space
instead of opening the list's highlighted row; after a mouse click focus
returns to the list. The same holds for every other button reached by
keyboard beside the rows: a sidebar view or section, the sidebar toggle, New,
the header search, Sort, the Views, Display and Visibility
menus, the connector import card, Close settings, and the selection toolbar's
Actions, Clear and Merge. Enter presses them as Space does, and a sidebar view
picked with the mouse focuses the list again. After a click on any other of
them, while the list shows rows, an arrow, j, k, Home or End brings the
keyboard back to the list. A
row's checkbox that a click left focused still leaves Enter to the list. Companies, People and lists share one sort, kept when one
of them is picked in the sidebar (even the open one); applying a saved or
default view sets its own. Names
are ordered on the server (case-insensitive, accents with their letter): a
company's name, else its primary domain; one with neither comes last both
ways. Reversing Last Interaction reorders only the rows already loaded. On
touch the filter drawer's **Sort** section offers Last interaction, A to Z and
Z to A. Its single-row desktop header: title, view-options group (sort and saved
views), then the shared
**New** menu and expandable Search. New has the same options as the sidebar. A pane too narrow for those
actions hides the view options, then shows **Visibility** as its icon alone,
then hides Visibility, and last the title, before New or
Search would leave the pane (People hides only Visibility's label, Visibility
and the title); each comes back once there is room.

People lists contacts across every team the viewer belongs to, from
the same Soup query with only CRM contacts opted in (`crmf`). The server collapses
duplicate full email addresses (case-insensitive) to one contact; contacts
without an email never collapse. Hidden contacts
and contacts under hidden companies are excluded by default. Columns are Person (name and
email), Role, Company and Last contacted. Person sorts by name (the contact's name,
else its email; neither comes last) and Last contacted by date, both from the
header like Companies; on touch the filter button opens a drawer with only its
**Sort** section (Last contacted, A to Z, Z to A). `Search people` matches name,
email or role on the server after a short typing pause, so results include contacts not
yet scrolled into view. The desktop header has the title, shared **New** menu,
and expandable Search; choose **Contact** from New. On touch, the floating
action above the dock reads **+ Contact** (opening the same New contact dialog
and navigating to the created contact) and People omits a duplicate inline
**New contact** button below the tabs. The **Visible / Archived** filter selects one view on People,
Companies and company Team. Archived is available to admins/owners; People recovery
is scoped to their current team. Search and sorting stay in place when switching.
Archived rows carry a chip. Open a record and choose **Restore** beside its identity
chip on Overview; the row leaves Archived and returns to ordinary lists and Cmd-K. People under
an archived company require that company to be restored first. There is no permanent
explanatory banner or recovery UI inside Cmd-K.

Admins and owners archive or restore several companies, or several people, from the
list selection: the selection toolbar shows **Archive** for its visible records and
**Restore** for its archived ones (both for a mixed selection, none when it mixes
companies and people), and a selected row's menu offers the same. On a phone, a
row's long-press sheet has **Select**; taps then add or remove rows, and the
floating create button hides until the selection clears. One
confirmation names the record or gives the count, the writes go a few at a time
over the per-record endpoints, and a failure keeps the confirmation open on the
records still to save. A person archived with their company is skipped on Restore
and a notice says how many.

Manual company and person creation records the authenticated creator. Across
both team-level and company-scoped person creation, an email at another
member's private company domain is refused without revealing the company's
identity (including when mail from that domain is blocked), and an email held
as a primary or further address by another member's private person or a person
of their private company is refused without identifying the holder. The private
owner may still add a person at their own active private company (keeping the
private parent even when that domain's mail is blocked); an archived private
company is refused explicitly instead of creating a Team-visible unfiled
person. That refusal (CONFLICT with `companyArchived` in GraphQL) promises no
restore, since a member can't restore and no other admin sees the private
company: **New contact** tells an admin to restore it first and a member only
that the company is archived; the REST and AI tool messages state who can
restore. Replaying a person creation cannot bypass its own or its parent
company's private ownership. Email and domain lookups return no inaccessible
record, including to admins and team owners. CSV imports resolve requested
domains in batched ownership-filtered lookups; contact imports match existing
visible contacts by email first, and new company or contact creations that hit
invalid, private-domain, private-address, or contended conflicts are skipped
per row without stopping unrelated rows. Company and people lists, single-company
contact rosters, search, associations, call linking, pipeline entry checks, admin
company and contact merges, email-privacy and blocked-domain lists, personal and
team event/webhook audiences, team activity and attention feeds, newly added CRM
entity-reference properties, and GraphQL `soupUpdates` hydrations enforce
private company, private contact, and private-parent ownership with no admin or
team-owner bypass.
`GET` and `PUT /crm/companies/{id}/visibility` and `/crm/contacts/{id}/visibility`
(SDK `visibility()` and `setVisibility(to)`) read and change whether a record is
Team or Private. Anyone who can read the record reads its visibility; only a
caller who may change it (`authoring`) also gets `eligibility`. Only the
person's own session changes it, behind `enable-crm-private-records`: anyone
the flag is off for, a program acting with their access (an agent, a routine,
an artifact's page, an account manager's credential, a code-mode request), an
API key or SDK token, and an internal service get `private_records_unavailable`.
The same goes for moving a person into or out of a private company, which
changes their visibility too. When the flag can't be read (twice), the read,
the change and such a move answer 503 `private_records_availability_unknown`:
try again. A request that sets the
visibility the record already has tells no one. A company's change tells
whoever loses or gains it about its Team people too, as the company's viewers,
except a person archived on their own at a company that isn't archived, whom
plain members never saw.

In the app, record headers show **Just me** for a private record (a person under
a private company too) and **Team** otherwise; the REST company and contact
details carry the effective `private` (the contact detail also `ownPrivate`,
whether the person is private apart from their company), and older servers omit
them (read as Team, and as private only through the company).
With the flag on, **Who can see this** beside **Archive** reads the visibility
route only when its menu opens, disables a refused choice with the reason mapped
from `eligibility` (a read answering `authoring: false` carries none), and maps
refused writes by `code` (`private_records_unavailable` says so and keeps the
control; a 503, whether the flag couldn't be checked or another change held the
lock, asks to try again). The person's company picker marks
private companies (`private` on CRM company search items; Soup GraphQL rows
also resolve `private`, which the web selects only once every server serves
it, since a server without a selected field refuses the whole Soup document)
and, before moving a Team person under one, reads both records' visibility: a
refusal is shown without sending, otherwise it asks to confirm. Moving a person
who is private only through their company to a Team company asks to confirm
too, and removing that company says the team will see them. Either check reads
the chosen company's visibility first, so for any move of such a person it asks
to try again when that read can't check the rollout. With the flag off
it leaves private companies out for a Team person and locks the company of a
person private only through their company. New companies and people start as
Team. With the flag on, **New company** and **New contact** offer a button
reading **Who can see this:** and the choice (Team or Just me), and send
`visibility: PRIVATE` on the GraphQL create, which stores the record private
in the same transaction under the visibility route's locks and checks: only the
person's own session (a program gets
`PRIVATE_RECORDS_UNAVAILABLE`, an unread flag
`PRIVATE_RECORDS_AVAILABILITY_UNKNOWN`), and a creator without CRM access is
refused. A Team create sends no `visibility`, so an older server still takes it.
**New contact** reads the chosen company's visibility: a person at a private
company follows it, shows as Just me with Team disabled (`inherited`), and is
sent without a visibility. Until that read answers, the control claims neither
(a skeleton, `aria-disabled`, it doesn't open); a failed read shows **Try
again** after the label, and pressing it reads again. It stays one button, so
focus stays on it. A create meanwhile sends the chosen
visibility, and the server
keeps a person at a private company private through it. A private person filed by email domain joins an
existing company at that domain (their own private one, or a Team one) but
never creates one: a new Team company would show teammates the domain, so
they stay unfiled. The create takes the team's email-privacy lock before the
private-records lock, as a Team-to-Private change does. REST creates, CSV
imports and the agent tools keep creating Team records, as programs can't make
records private.
**New contact** also takes an optional role, one phone number (while
`enable-crm-phone-numbers` is on) and a LinkedIn profile, sent as `role`,
`phones` and `linkedinUrl` on the same create and checked as the record's
editors check them (the same field components); a number or profile link the
record would refuse is marked inline and keeps **Create Contact** disabled.
Its company picker (also a new person's company in a contact pipeline's **Add
contact**) and the desktop
phone country list (also **Add phone**) highlight the first match as you type,
like Add deal's search (`HighlightFirstMatch`), so Enter picks it and the arrows
move on from there; the Enter that confirms an input method's text picks
nothing. The phone sheet on touch is a tap list. The company picker clears its
search whenever it closes, also after picking the chosen company again. Its
rows take their ids from their companies and the highlighted row stays
rendered while the list scrolls, so the search's `aria-activedescendant`
always names a row in the page. In the chosen field and the list's rows the
domain takes only the room the name leaves, so a short name stays whole and a
long name is cut only once its domain is gone. A pick, Escape, Tab or Shift+Tab
returns focus to the company field, also in the phone sheet, where Tab from the
last field would otherwise wrap to the first; pressing or tapping another
control closes the list and leaves focus there, and the dialog or phone sheet
stays open. A tap above the phone sheet while the company list or the
visibility menu is open closes only that, as a click outside the desktop dialog
does; the next tap closes the sheet.
While a deploy rolls out, a server older than the web refuses the new input
fields as unknown; the dialog says Just me or the details can't be added yet
instead of a generic failure, and never retries a Just me create as Team.

Verify company domain validation by creating a company with an allowed business
domain, then adding a contact whose email matches it. Personal email provider
domains must still be rejected as company domains.

With the client cache available, the standalone company and contact dialogs can
queue a create while offline. The dialog closes with a queued confirmation and
the record appears in CRM after reconnection. Adding a new record directly to a
pipeline waits for the server to assign its record ID.

Team admins and owners merge duplicate companies (`enable-crm-merge`, on for
everyone since 2026-12-11). Select two or more companies in a Companies list
and press Merge in the selection toolbar, or choose Merge companies (several selected) or Merge
with… (one) from a row's menu; on a phone, long-press a row for Merge with….
Merge with… first asks for the other companies of the current team (search by
name or domain, which reaches past the recent companies; tick them). Outside a
phone sheet the search is a combobox over a listbox of the rows, as in the
entity pickers: the arrow keys move the highlight from the search, Enter ticks
it, and rows aren't Tab stops; a sheet keeps tappable checkboxes. Escape goes
back a step like Back (review, then the record to keep, then the list) and
closes only from the first step. Then choose the company to keep and review: its domains, what moves to
it, pipelines where it ends up with several entries (kept separate), values
that differ (the kept company's win), what email sync does, and, when a
teammate's email sharing names a merged company, Keep sharing the same mail or
Stop sharing it (Keep is unavailable when it wouldn't fit); that teammate then
gets one "Your CRM email sharing changed" row in Notifications, under Email,
naming no company, count or person, which opens Settings → CRM. People under
different companies with the same address are merged in the same merge: the
review's "People in more than one of these companies" section shows one card
per group (people linked by a shared address), its address, a choice of whom
to keep (by default the person under the company being kept) and that people
merge's own review (addresses afterwards, what moves to the person kept,
values that differ, and Keep or Stop for teammates' sharing that names a
person merged away). Choosing someone else reviews again in place, and Merge
waits for it. One confirm merges the companies and every group in one
transaction, each group a people merge of its own in the merge log (aliases,
Activity, notification refiling); a teammate whose rules changed gets one
notice, about companies if a company rule of theirs changed. A group with an
archived person, more than 11 people, or more than 50 groups keeps the block,
which says which; an archived person's line has Restore, which restores them
and reviews again (a refused restore says so and keeps the block). The API keeps
`blocked: same_address_people` beside `peopleMerges`, so an older client still
shows the block; a commit resolves it by naming one people merge per group
(`people`), and `keepPeople` on the preview chooses whom each keeps. A review that changed before the confirm is fetched again with a
notice; when the merge flag couldn't be read, the review stays open with a
"try again" notice (or Try again, if the review itself hit it). A review that
gets no answer (a dropped connection) says it couldn't load and offers Try
again; a confirm that gets none keeps the review and says to merge again under
the same request key. Refusals keep their own message. A merge the mutation
queue holds can be closed: offline, the dialog says so at once; online (a cache
owner handoff, other writes queued ahead), it says sending is taking longer once
the merge has been held for two seconds. Once offered, Close stays until the
merge answers, even if the connection comes back first. Closing clears the list selection, the
merge still runs once, and its toast (or, if it is refused, a failure toast)
comes when it answers. Outside phone sheets, keyboard focus stays in the dialog
as the steps change: the search, the record kept, Try again or Close, a ready
review's Back (never the merge itself), and the merge when its review stays for
another try, or Restore when a restore is refused. Tab stops once in each
radio group, on its checked choice, also when it wraps. When a merge opened
from the selection toolbar closes without merging, focus returns to the
toolbar's Merge; otherwise the list's focus and the keyboard return to the row
of the record that stays after a merge, or else to the row the merge was
opened from. The dialog
closes as soon as the server has merged, and lists read again behind it. After
the merge a toast offers Open, the merged companies' old links and
chips open the company that stays, and its Activity section (side panel) shows
one "merged … into this" entry with the team-visible values it dropped. A
merged record whose name the record kept or another merged record shares is
named with the first detail none of them shares (a company's primary domain; a
person's primary address, then company), written into the entry at merge time.
The entry and its dropped values wrap in the side panel instead of cutting
that detail off. The review names each record the same way, the one kept
included (the preview's `survivor` and `sources` carry it as `label` only when
a namesake needs one), in its summary ("… goes away. Links to them open …"),
its sections, the people a company merge lists and the toast. Under
**Different values** the name beside a dropped value wraps in its column on a
phone instead of running past it.
Notifications about a merged company, such as a mention in its Discussion,
stay in Notifications as notifications about the company that stays and open
it at their message. The same
merge is available through `POST /crm/merges/preview` then `POST /crm/merges`,
the SDK's `crm.merges`, and the agent's PreviewMerge and MergeRecords tools.
Verify with two throwaway companies on desktop and at phone width.

Duplicate people merge the same way from a People list: Merge in the selection
toolbar, Merge people (several selected) or Merge with… (one) in a row's menu,
or a long-press on a phone. Merge with… searches the current team's people by
name, address or company. People lists, Quick Access and that search keep one
person per primary address, so Merge with… lists first the other people who
hold any of the first person's addresses, primary or further
(`GET /crm/contacts/{contact_id}/same-address`: team-scoped, the caller's
visibility, archives left out, at most 50, with the addresses they share), and
keeps those that match while a search is typed, the shared address included;
each row shows the shared address, then the company that tells them apart, and
their other addresses still match a search. The list waits up to 1.5 s for that
lookup before listing anyone, and rows on screen never move: whoever a later
answer brings goes below them, until a new search. A failed lookup lists
nobody more and leaves the search as it was.
The review lists the person's addresses after the merge (its primary
first), what moves, pipelines, values that differ, email sync and teammates'
sharing, as for companies; a teammate's notice and Sharing history then say
people were merged. The person kept keeps their company, and anyone merged
from another company leaves it: the review's Companies section says
"<name> leaves <company>", naming people as the review does but never by that
company (`leavingPeople[].label`; a person without an address is then just
their name). A person kept
under a company can't take, as their primary address, a work address of
someone leaving another company that isn't on their own company's domain
(they have none of their own, or it is their primary and the person leaving
holds it as a further address or as their primary on their company's domain):
email sync would file that person under their company again, so the review
says "Keep someone else" and lists each with their company. A person kept
without a company may.
After the merge a toast offers Open, and the merged people's old links open the
person who stays, as do their notifications, listed in Notifications under the
person who stays. The person kept shows the merge in their Activity section, as
a company does. The routes take `recordType: "contact"`, and the SDK has
`crm.merges.previewContacts` and `mergeContacts`. Verify with two throwaway
contacts on desktop and at phone width: the person who stays has every
address, pipeline entry, task reference and discussion message. For people
under two companies, check the Companies line, that the kept person stays
under theirs, and that the other company's Team tab no longer lists them.

Desktop `Search companies` and `Search people` start as outlined icon buttons
and expand into the shared Email/Tasks search bar. Command-F expands and focuses
the field. Escape leaves the field with the query kept, and Escape in the list
keeps it too; Close clears the query and returns to the icon.
Both searches narrow the list on the server after a short typing pause and keep
its sort and paging: Companies match a company's name (its own, else a domain's
directory name) or any of its domains, People a contact's name, email or role. A
website address typed or pasted into Companies
(`https://www.example.com/pricing`) matches by its host. Neither uses the search
service, so a new company is found at once.

On touch devices, CRM uses the same scrollable pill tabs as Tasks in the top
header: Companies, People, Sales Tasks, Sales Email, Sales Notes, Sales Calls, available pipelines, and
enabled lists. Swipe the
strip horizontally to reach every destination; the selected tab stays visible.
The tabs remain available inside pipelines, with no hamburger button. Company
filters lead the strip when available. On mobile, pipelines omit their title
and sharing row and use an edge-to-edge table, below the floating tab strip and
above the bottom dock. Their toolbar is the database page's touch toolbar: the
pipeline's actions on the first row, then the view tabs and the view's controls,
with **View actions** (rename or delete the selected view, or create one) for
those who can change views. The compact
**Pipeline actions** button opens rename, **Export CSV**, **Import CSV** (editors) and sharing controls;
only owners see **Trash pipeline**, which requires confirmation. Sharing opens the existing share dialog. On touch, the floating action above the dock follows the active CRM view instead of staying **+ Company** everywhere: **+ Company** on Companies, lists, and company pipelines; **+ Contact** on People and contact pipelines; **+ Entry** on editable generic pipelines (omitting the duplicate toolbar **Add entry**, and hiding the floating pill when read-only); and **+ Task**, **+ Email**, **+ Note**, or **+ Call** on Sales activity tabs (each omitting the duplicate inline header button). CRM Settings suppresses the floating pill, and members without CRM access on a shared pipeline keep the app-wide **+ New** pill and toolbar **Add entry**. People keeps its search and visibility menu below the tab strip. The embedded detail stack stays out of the mobile flow, so selecting a
row navigates in place.

Verify touch spacing with a nonzero top safe area (for example 47px): the CRM
tab strip and the Settings header clear the status bar, with and without the
email opt-in banner above them, while standalone company/contact Overview and
Team, Emails, Files, Tasks, Projects, and Calls clear both the status bar and floating
record navigation. Switch tabs and check the first title/search control is
visible and tappable. Scroll to the end to check content clears the dock. Repeat
at tablet width; desktop retains its usual spacing. An embedded record header
consumes the top inset once, so its content must not add it again.

On desktop, clicking a company or a person in the list (or pressing Enter on a
focused row) opens its details inside the CRM workspace, keeping the left
navigation visible. Each record has its own URL: `/app/companies/company/<uuid>`
or `/app/companies/contact/<uuid>`, keeping the list's `sN.crm.tab`, and
`/app/companies/pipeline/<uuid>/company/<uuid>` (or `/contact/<uuid>`) for a
record opened from a pipeline. A record tab other than Overview adds its name,
as in `/app/companies/company/<uuid>/team`. Browser Back returns to the list
with the same filters and list scroll position, and Forward reopens the record.
The top breadcrumb reads `<Companies, People, list or pipeline> > <record>`;
click the first segment to return the same way. Selecting another sidebar entry
shows that list in place of the details; selecting the record's own list returns
to it. Shift-click (or Shift+Enter) opens the record in a separate split, also
inside Customers, unless another split already shows that record. On desktop,
every way to a company or contact — Companies, People, pipeline rows, record
links, `/app/company/<uuid>` and `/app/contact/<uuid>` links (which **Copy
link** still copies), `@` mentions, search and Command-K results, favorites,
and CRM discussion notifications — brings forward and focuses a split already
showing that record instead of opening a second copy, on both plain clicks and
Shift-clicks. A contact opened on its own opens under People, so its breadcrumb
returns to People. The old id of a company or contact merged into another (an
old link, mention or bookmark) opens the record it went into under that
record's own id, on the tab and Discussion message the link named, replacing
the old entry so Back skips it, on desktop and touch;
when another split already shows that record, the split with the old id steps
back (or closes) and that one comes up. A link from before contacts had CRM
ids names a person by email (`/app/contact/<email>`) and a company by its
`@domain`; it opens the record under its id, on desktop and touch, so Copy link
and Back use the id, and brings forward a split already showing it. When the
team's CRM has no such record, or the reader has no CRM access, a toast says
why, as for an old contact chip, and the link opens nothing (a page loaded from
it shows the record's load error). Touch devices keep the standalone record
pages; a Customers record URL redirects there unless it opens a linked
item inside Customers.
Each record opened from the details appends a breadcrumb and a history entry: a
contact from a company's Team tab gives `Companies > <company> > <contact>`, and
opening a person's company from its company pill gives `People > <contact> > <company>`. Opening a record
already in the trail (such as the contact's own company from `Companies >
<company> > <contact>`) returns to it instead of adding a duplicate. Back and
Forward restore the trail; a reloaded or shared record URL shows only `<list> >
<record>`. The CRM sidebar stays visible throughout.
Contact properties look like task properties, in the header and in **Record
details**. The header's email pill shows the primary address, `+N` for the
others and a caret, and hovering lists every address; a blank contact shows an
empty **Email** pill named **Add email**. **Record details** lists one line per
address with an envelope icon, **Primary** beside the primary, and an **Add
email** pill below. The pill, an address or **Add email** opens the email
editor: an address field (Enter or **Add** adds it and keeps the field for the
next one; Escape closes it and invalid input stays) above the same address
rows. Each row offers **Remove** (a trash icon) and **Make primary** (a pin)
when it can take them: on desktop they appear while the pointer is on the row
or focus is in it, and on touch they always show. Removing an address deletes
nothing; the contact's Emails tab and the email attachments in Files then stop
covering that address (threads linked via the Contacts property remain listed to
viewers who can read them). Removing the primary promotes the oldest address left. Emails and
Files cover every address of the contact. The editor takes the next change as
soon as the record shows the saved one; lists that show the contact catch up after.

On touch, Escape in a dialog opened from **Show details** (the email or domain
editor, the company dialog, **Email contribution settings**) closes only that
dialog and returns focus to the control that opened it. A touch tablet shows
these as centred dialogs over the sheet rather than drawers in its stack, so
verify at 820px touch as well as 390px.

A person's LinkedIn profile is a field of its own. Once set, a **LinkedIn**
chip follows the company pill in the header and opens the profile in a new
tab; **Record details** has a **LinkedIn** row after **Company**, showing
`linkedin.com/in/<name>` with **Remove LinkedIn** and **Edit LinkedIn** (on
hover or focus on desktop, always on touch), or **Add LinkedIn** when unset.
Edit and Add open one field with **Save**. The server stores a profile link in
one form, `https://www.linkedin.com/in/<name>` (with or without `https://`,
`www.` or a country subdomain), and refuses anything else, such as a company
page or another site. The field applies the same rule from its first blur or
**Save** on: it shows *Enter a LinkedIn profile link, such as
linkedin.com/in/name.* under the field and **Save** sends nothing until it is
fixed. Spaces are dropped as they are typed or pasted, and the field holds at
most 2,048 characters. Hovering a person's address
or mention shows **Open LinkedIn** after **Open contact** when a profile is
set, under the same rule as **Open contact**. A people merge keeps the profile
of the person kept, else the first merged person's, and the review lists a
differing one under **Different values**. The SDK (`contact.linkedinUrl`,
`contact.setLinkedinUrl`, `contact.clearLinkedinUrl`) and `PUT`/`DELETE
/crm/contacts/{id}/linkedin` do the same; `GetCompany` lists each person's link.

A person's role at their company (Owner, Head of Sales) is free text and a
field of its own, not a property. **Record details** has a **Role** row after
**Company**, showing the role with **Remove role** and **Edit role** (on hover
or focus on desktop, always on touch), or **Add role** when unset; the phone
**Show details** sheet has the same row. Edit and Add open one field with
**Save**. The field takes at most 100 characters: typing stops there and
*Up to 100 characters.* shows under it, and a longer paste keeps what fits
with *Pasted text cut to 100 characters.* Saving trims the role and makes each
run of spaces or line breaks one space; blank text is never sent, and the
field is marked with *Enter a role.* until text is typed. People shows the
role in its **Role** column, and `Search people` and a company's Team search
match it. A people merge keeps the role of the person kept, else the first
merged person's, and the review lists a differing one under **Different
values**. The SDK (`contact.role`, `contact.setRole`, `contact.clearRole`) and
`PUT`/`DELETE /crm/contacts/{id}/role` do the same; `GetCompany` lists each
person's role.

Phone numbers are built-in person fields, available when `enable-crm-phone-numbers` is on. **Record details** offers **Add phone**, **Edit phone**, and **Remove phone**, including the phone **Show details** sheet. Include an international country code; national-only numbers and extensions are refused, and so is a number outside its country's ranges (the field's rule, which API, SDK and agent writes apply too through `PhoneNumber::is_valid`), unless the contact already has it. Saves wait for the server, and a refused value stays in the editor with its reason. Each number has a **Call** link in the header and the user hover card (or its phone sheet); these actions require CRM access. Links use `tel:` with the normalized number, while labels use readable formatting. Verify add, change, remove, refusal, and access revocation at desktop and phone widths. Older servers omit `phones`, hiding the editor. The SDK exposes `contact.phones`, `readPhones()`, `setPhones([...])`, and `clearPhones()`; GET/PUT `/crm/contacts/{id}/phones` and `GetCompany` expose the same numbers. PUT replaces by default; CSV uses `append: true` to retain existing numbers. Manual entry and each CSV row accept up to ten distinct numbers; a larger set retained by merges or repeated imports can be replaced without increasing its count. Merges keep the union of distinct numbers, preserving the survivor's source for duplicates. Calls never supply numbers automatically.

Built-in field edits reach every open copy: with People, Companies or the record
open on a second device (or as a teammate), an edit to a person's name, role,
addresses, phones, LinkedIn or company, or to a company's name, logo, domains or
email sync, shows there within seconds without a reload, in the list rows, the
open record and the company's Team list. A teammate who can't see the record (a
plain member for an archived one, anyone but its owner for a private one) gets
nothing. Archive and restore reach them the same way: on archive, members' open
lists drop the record (a company with its people) and an open copy shows it
unavailable, while admins' copies show it archived; on restore, it comes back for
everyone who can see it. A company's people are sent with it however many there
are, each private person to their owner alone, so open People lists drop them on
archive and show them again on restore without reading the list again.
Creates reach them too: a company or person added by hand, by a CSV, HubSpot or
Attio import, or by an agent tool, with the company a new person's address
makes, reaches everyone who can see it (a Just me record its owner alone). A
list the cache doesn't keep (a search, or A to Z order) reads again for a
record it doesn't show and could: its archived filter matches the record, and
its search finds it (a person's name, primary address or role; a company's name
or domain, a website address by its host) or, with no search, the record is new
(its last change within a minute of its create), so an older record a teammate
or email sync changes doesn't read an A to Z list again.
Patches arriving together read it once, and a stream of them (an import) at
most every five seconds. Records email sync adds send nothing and show on the
next read.
An open person card (hover card or phone sheet) follows too: a member's
**Open contact** goes away when the person is archived and returns on restore,
and a card opened after a change made while no card was open shows it.
Verify with two browser contexts, one at phone width.

The company is one split pill: its name opens the company, or brings forward the
split that already shows it. Shift-click opens a separate split on desktop, and
also brings forward a split that already shows the company. Its caret opens the
editor. Hovering the name shows it in full, with the reason
when the email domain sets the company. A contact without a
company shows an empty **Company** pill (**No company** in **Record details**)
named **Add company**, whatever its address. Contacts whose primary is a known
personal-provider address, and that hold no address on their company's domain,
can also switch company: the caret opens the Tasks singleton picker; on touch,
select a company then **Done**. Cancel keeps the original relation. **Remove
company** sits in the same editor for every linked contact that holds no
address on the company's domain; a contact that cannot switch gets an editor
with that action alone. It asks for confirmation first. A rejected removal
stays in the confirmation with its message. A contact with an address on its
company's domain has no caret, with the reason in its tooltip, and the one
address that links it to the company shows no **Remove**. Extra addresses can
still be added to it.

Pending controls prevent duplicate saves; rejected edits retain their draft for
retry. The server enforces the same eligibility (see
`docs/design/crm-contact-creation.md`). A server that does not list a
contact's addresses leaves them read-only, with **Add email** only when blank.
Another contact with the address in the same team rejects the change without
merging; restricted matches return generic feedback. Foreign-team destinations
and new links to archived companies are rejected.

Edits preserve contact ID, team, discussions, references, interaction dates and
archive state. Restore a visible child through its archived company before
moving it. Personal-email sync reuses a unique existing contact, preserving its
chosen company through sent/received refreshes and source cleanup. Ambiguous
matches are left unchanged. CRM settings and domain admission still apply.

A company's header shows its domains as one pill, like a contact's **Email**:
the primary domain (the first), `+N` and a caret, with every domain on hover;
it opens the domain editor, an add field above one row per domain. **Record
details** lists them under **Website**, one line each with the primary first,
followed by **Add domain**. Adding a
domain the organization also uses files its mail and new contacts under this
company instead of a company of their own; the company keeps its name and
primary domain, and contacts already filed elsewhere stay where they are.
Personal email providers are refused, and so is a domain another company of the
team has: the message names that company, or says a company the person can't
see has it. Creating a company at a taken domain says the same; the server
refuses every holder alike, so the app names one only when
`GET /crm/companies/by-domain` returns it. Every field where a company domain is
typed (the domain editor, **New company** and a pipeline's new company) reads
it as the CSV import does: a pasted website or email address becomes its bare
domain (`https://www.acme.com/about` → `acme.com`). A character no domain,
website or email address can hold (a space, a control or invisible character, a
straight or curly double quote, `<`, `>`, `\`) is dropped as it is typed, with
the caret kept in place, as in the LinkedIn field; an input method's text is
filtered once it is confirmed. Any other character no domain has is marked as
it is typed, and an unfinished value once someone tries to save it or leaves
the field. The domain editor's **Add** stays disabled until the value is
a domain; the dialogs' create button is disabled while the value is marked.
A teammate's private company answers as an archived company does for a member,
with no name and no mention of privacy, even to admins and team owners.
Each domain row, in Record details and the domain editor, has **Remove**, then
**Open website**, which opens `https://<domain>` in a new tab, and **Copy link**,
which copies that address and turns its icon into a check (on hover or focus on
desktop, always on touch). Tab reaches them from the domain; Enter opens or copies.
Removing deletes no contact or mail; new mail
from the domain is then filed as before it was added. The domain the company is
named after can't be removed until the company is renamed, and only a team
admin can remove a domain from a company whose email sync is off. Removing a
company domain leaves its **Blocked domains** entry in place until an admin
removes that entry in CRM settings. The SDK
(`company.addDomain`, `company.removeDomain`), `PUT`/`DELETE
/crm/companies/{id}/domains` and the `AddCompanyDomain` and
`RemoveCompanyDomain` agent tools do the same.

Company and contact headers put **Ask Macro**, then **Share** with `Copy link`, each
in its own island, before the side-panel toggle; a member without CRM access
never reaches a record, so never sees them. Closing the Share dialog returns
focus to **Share**, as on documents.
Desktop section tabs collapse to icons in narrow panes; each icon keeps a tooltip.
With the keyboard on the record pane (as a record opens, with nothing focused,
or after a click on its text), Tab, Shift+Tab and the number keys move along
them.
On phones and tablets, the current section appears as a labeled header island
with a caret. When the host collapses it, the section icon and caret keep its
accessible label. Embedded phone headers put the switcher below the breadcrumb
and actions so the record name and navigation retain space. Tap the switcher to
open the shared **Switch view** bottom drawer: every available section
has an icon and label, with a check beside the current section. Choosing a section
closes the drawer and updates the header label; Escape, backdrop tap, and drag
also dismiss it. Focus returns to the section trigger. Contacts do not show Team.
A Customers record link with a section (`/app/companies/company/<id>/team`)
opens on a phone on that section of the record's own page; a section the
record type lacks opens Overview.
The workspace's scrollable mobile view strip is unchanged. Copy-link islands are 40px square on touch with
a 24px icon. Verify both record types, section changes, dismissal, copy feedback,
and header fit at phone and tablet widths.

To archive a person or company, choose **Archive** after **Add to pipeline** in
the row under its name on Overview (its icon alone on phones). Confirming archives the record for the team while retaining its
history; Cancel changes nothing. While saving, the confirmation and the Archive or
Restore button show a spinner, duplicate actions and dismissal are blocked, and the
record turns Archived or active once the server confirms; the confirmation closes then,
while the lists and a company's people read again. The save is sent at once,
and in a browser reloading or closing the page no longer cancels it. A rejected save retains
the prior state and an actionable retry. **Archive** and **Restore** in a company row's menu on
Companies confirm the same way, with the same copy; on a phone the row's
actions sheet closes as the confirmation opens, so one tap confirms. Only team
admins/owners can archive or restore; other members see a disabled action.
Archive and restore reach teammates live (above); for what that push misses,
such as a client offline when it went out, a record a teammate has open reads
itself again when its split comes forward, when it opens over a cached copy, and
once each time one of its lists starts failing (Recent emails, any tab's list,
or References in the details panel): a member then gets the unavailable state
(Try again recovers once access returns) and an admin the archived record. A
list that fails while the record still reads keeps its Try again, which reads
the record again too. A record opened again after an unavailable answer shows
loading while it reads again, so one made Team again in the meantime opens on
the record, not on the earlier failure.

An archived record has a single **Archived** chip and a compact secondary **Restore**
button beside its name on desktop, grouped beneath it on phones, and the row under
its name has no Archive. Its toolbar keeps
Ask Macro, Share, Copy link and Details. Hover or focus the chip for the explanation; tap on phones.
Escape dismisses it. Restore is a separate focus target. Verify 320px and 390px phone
widths, aligned 24px visible controls and metadata, and separate 44px touch targets.
Tap above and below the painted Archived, Restore and company controls to verify
their expanded targets, then check focus after confirmation or cancellation:
confirming Archive moves focus to Restore beside the name, which can be pressed
again while the lists refresh, and Restore moves it back to Archive; Cancel
returns it to the control that opened the confirmation, and a refused save keeps
it on the button that was pressed, so Enter tries again. On phones the section picker is a radio group with one Tab stop: the arrow
keys, Home and End move between sections, and Enter or Space opens one.
A record's Emails, Recent emails, Files and Calls lists (and Sales activity's
lists) are each one Tab stop that highlights the row used last, or the first:
the arrow keys, j/k, Home and End move the highlight as in a Soup list, pointing
at a row moves it too, and Enter or Space opens the row where a click would (a
split already showing it comes forward); Shift+Enter opens it in a new split.
On a record, Tab and Shift+Tab from one of these lists move to the next or
previous section, as from the record pane, so links and reference pills inside
a row are reached with the pointer; in Sales activity's lists Tab goes on to the
links and reference pills inside the rows. A company's empty Emails tab says
threads with its domains, or linked to it or its people, show up there; a
person's says the same for their addresses.
An archived record's email lists don't read its mail, which the server refuses:
Overview's **Recent emails** says "Hidden while this person is archived." (or
company), and **Emails** says the emails are hidden. Restoring a person loads them
in place, without a reload, unless their company's email sync is off. A person whose company has email sync off gets no **Recent emails**, and **Emails** says sync is disabled
for their company.

Company archive archives all its people and turns off team email sync. Restoring the
company requires an explicit confirmation: every person is restored, including those
archived individually. Restore turns email sync back on unless a company domain
or its parent is explicitly blocked for the team, and queues earlier mail using
existing personal consent. Verify company **Recent emails**, company **Emails**,
and person **Emails** load again without a reload. A person whose company is archived offers **Open company**
so that restoration happens there first. Unfiled people restore directly. Company row
**Archive / Restore** actions also confirm the cascade. Both information panels, on
desktop and in the phone **Show details** sheet, list **Record details**, then
**Properties**, then the company-only **Lists** and **Email sharing**, with
**References** last; as in a task's or document's panel, Properties come before
References. Record details rows use the same text size and small muted labels as the
Properties rows. Neither panel has a
duplicate visibility control. A contact's
Properties hold the team's custom properties only, like a company's, and
**Add property** leaves out task-only properties. **Add property** attaches one, such as a Job title text,
and it saves, clears and survives a reload like a company
property. Its value field opens right after picking or creating it, and a value
typed straight away is saved after the add, not cleared by it. On a phone the panel opens from **Show details** in the record header.

Verify successful changes update open People, Companies, Team and ordinary Cmd-K;
late responses must not reintroduce archived rows or hide restored rows with an
old empty page. Returning to a cached company
must show confirmed embedded contacts. Failed reads after a successful save must not
claim the save failed.

Their information panel is the same floating bubble. On a pane at least 900px
wide it opens beside the record on each visit and the overview pads so the
bubble does not cover it; clicks on the record leave it open. When another
split narrows the pane below 900px the bubble closes, and it opens again when
the pane widens. Narrower panes keep it closed until the toggle, and then it
covers the record until a click
outside or the toggle dismisses it. Touch uses the bottom drawer. The open
state is not restored on a later visit.
It copies the record's direct URL and its icon turns into a check (no toast); this is also
available in the embedded company and contact breadcrumb header.

The Team, Emails, Files, Tasks, Projects, and Calls views share a compact
toolbar. On desktop, search stays on the left with existing filters and creation
actions on the right. On touch, search has 16px of space below the header and
fills the row beside the filter button, or the whole row without filters.
Email importance and inbox choices open in the shared filter drawer.
Section creation actions appear at the bottom right above the navigation dock,
replacing the default app-wide action: Add contact, New email, New note, New task,
New project, or New call. Add contact is available once the company is loaded and visible,
including companies without a domain; contact emails may use any valid domain.
Email-sync gates, recipients, and task associations still apply. With company email
sync off, New email stays visible but disabled; New company must not replace it.
When email sync processes a message sent to a manual unfiled contact's work
address, it reuses that contact and preserves the Company field. It can still
create or update the work domain's company independently.
Keyboard focus and
higher-priority composers suppress the floating action; leaving the section
restores the default action. Search remains visible for empty lists.
Verify filter changes, section changes, disabled creation, and bottom-row clearance
on phone and tablet; desktop creation controls must stay in the toolbar.
Team rows show a profile photo when available, otherwise a
letter avatar at the same 16px size as channel list icons. Team uses the same Soup
row component as Emails, Files, and Calls: the avatar, name, and email are inline,
the last-contacted timestamp sits at the right, and the side gutters and row
spacing match. There is no column-heading row. Team loads 50 contacts at a time
(name, else email, A to Z) and fetches the next page as you scroll to the end;
its search asks the server, so it finds people on pages not yet loaded.
Emails, Files, and Calls search the loaded row titles and supporting text and
continue loading pages when the current pages have no match.
Emails, Files, Calls, and References rows open their items without selection
checkboxes, including on touch devices.

A company is laid out like a project. On desktop, its split header or embedded
breadcrumb header shows rounded view tabs for `Overview`, `Team`, `Emails`,
`Files`, `Tasks`, and `Calls`, collapsing to icons when narrow.
Touch headers use the section drawer described above. Its top bar, on the
record's page and in the Customers workspace, has **Ask Macro** and **Share**
with Copy link, each its own island. Overview shows the name, then a row with
the domain pills, **Email**, **Task**, the solid **Add to pipeline** and, last,
**Archive**, which wrap together (on phones as icons on their own line), then the generated description and `Last interacted`, each row 16px
apart, then a
**Pipelines** section, **Recent emails**, and the Discussion. Email addresses
the people on the company's first Team page that have an email, in a new
composer where the sending account can be changed. Ask Macro opens a new agent
split with the company attached. People are added from the **Team** section.
Recent emails
shows up to five threads with the company, collapses, and its View all opens
the Emails section. A thread opens over the Overview; Shift-click opens it in a
new split, and one already open in another split comes forward.
Pipelines stacks one full-width card
per row of a pipeline you can open that references the record. A card's header
strip names the pipeline (a lock marks a private one); below it, the row's fields
are a list, one field per row with its label in a left column and its value
beside it. On a narrow card (under 520px, as on a phone) the label column
narrows, and prose (text with a line break, or longer than a short phrase)
drops below its label to take the full width. Collapsed, the card lists the
first six filled fields, cuts prose to two lines and offers `Show N more` in its
footer. Expanded, it lists every filled field in column order with prose in
full, paragraphs kept, then folds the empty ones into one `N empty fields` row
naming them; opening that row lists them in place, each saying `Empty`, and
moves focus to the first. A card with six filled fields or fewer shows them
all, prose in full, with its empty ones folded below, and has no footer until
that row opens. Emails and other single-line values stay on one line and end
in an ellipsis when cut. A value cleared in place keeps its row until the card
folds again; a folded field that gets a value leaves the fold at once. The footer's `Show less` stays pinned to the bottom
of the view while the card runs past it, and collapsing scrolls the card back
into view. Cells edit like the pipeline table's when you can edit that pipeline, and the cards read their rows again every 5 s, as the table does, so an edit made in the pipeline, on another device or by the agent shows without a reload. Inside Customers, the header's
`Open <pipeline>` button opens it. The `Pipelines` caret header collapses and expands the cards, like the Discussion
header; both start expanded on each visit. The
section is absent when the record is in no pipeline.
When pipelines are enabled, **Add to pipeline** in the row under the
title, before **Archive** (a plus icon
on phones) lists the team's pipelines of the record's type, by name; generic and
trashed pipelines are never listed. A pipeline the record is in shows a check and
`In <stage>`; one you can only view or comment on is greyed, with the reason in a
tooltip (on touch, under its name). A contact cannot join a contact pipeline it
is already in; a company can, as another deal. Hovering (on touch, tapping) a
pipeline lists its stages under **Choose stage**, with a back row on phones.
Choosing a stage adds the row at once and shows `Added to <pipeline> at <stage>`
with the new card in Pipelines; a stage with required fields opens **Add deal**
(or **Add contact**) with the record fixed and the stage chosen. With no
matching pipelines the menu says `No company pipelines yet` (or contact).
Team lists the contacts with `Add contact`. Emails (and Overview's `Recent emails`) keeps the
`Signal`/`All` and `Team`/`Me` toggles; `Team` shows teammates' threads even to
a viewer with no connected mailbox, and also merges viewer-readable threads
whose `Companies` property names the company or whose `Contacts` property names
one of its visible contacts (including when the company has no domains; setting
the property never shares the thread). It leaves out a teammate's thread that
copies a contact of a company with email sync off, and, for a plain member,
one that copies a hidden contact or a contact of a hidden company. Files, Tasks, and Calls list items
*associated* with the company: its `Companies` property names the company, its
`Contacts` property names one of the company's contacts, or it @mentions (or a
message attaches) the company or one of those contacts. Tasks and References
also list a task whose own custom entity property (one a team or a person
created, such as a `Contact` property) names the company or one of those
contacts; Files and Calls do not read custom properties. Agents link a task
through the built-in properties: SDK `tasks.create({ customer })` and
`task.setCustomer(record)` write `Companies` and `Contacts` as the Customer /
Contact pill does (a contact also sets its company, a lookup that found no
record is refused, and `null` clears both), and SDK `properties.create`
refuses the look-alike names the app only notes, whatever the type.
Contacts beyond the Team
tab's first page count, hidden contacts count only for team admins and owners,
and an item matching several ways appears once. Files lists non-task documents
plus attachments of emails with the company's domains, leaving out images the
email shows inline (signatures). Tasks is the Tasks list
with that scope, grouping, and Load more; `Search tasks` matches task names
within the scope (not content). Its `New task` composer pre-fills the company.
Projects lists the projects whose `Companies` or `Contacts` property names the
company or one of its contacts, or whose Discussion mentions it, as the Projects
view's rows (status groups, row menus, Load more); `Search projects` matches
project names.
A row opens the project in its own route (Shift-click in a new split), and
`New project` opens the project composer with the company in `Companies`.
Calls includes calls linked automatically from their participants and calls
whose thread mentions the company. The side panel keeps Properties and Sharing,
and adds **References**: associated items of any type (documents, tasks,
channel messages, email threads and calls with the property, events, chats,
projects, and companies or contacts whose properties or Discussion name the
company) as compact icon-and-name rows, paged as it scrolls. A channel message
row opens its thread; a reply surfaces as its thread's row. A document
Discussion message makes its document the item. Initiatives and database rows
are not listed.
When a record list fails to refresh (for example, the record became
inaccessible), it replaces its rows with `Couldn't load this list.` and
`Try again` reloads it; a failed later page keeps the rows and shows `Couldn't
load more.`
A contact has the same layout with `Overview`, `Emails`, `Files`, `Tasks`,
`Projects`, and `Calls`: the name sits beside a profile photo when one exists,
otherwise initials; its top bar has **Ask Macro** and **Share** with Copy link. Email opens a new composer to that
person, where the sending account can be changed; it is disabled without an
address. Ask Macro opens a new agent split with this person attached. Task opens the task composer with
the record (and a person's company) already in Companies and Contacts, as
the Tasks section does; it is on companies too. Share, on both records, sends the record to a
channel or a direct message with an optional note; its dialog's lower card says
the record is shared with everyone on the team who can use CRM and that sending
attaches it without changing who can open it. Overview's row under the name holds the email and
company (opens it) pills, then **Email**, **Task**, **Add to pipeline** and **Archive**;
`Last interacted` sits under it, followed by the contact's Pipelines cards and up to five recent emails
(collapsible; View all opens Emails) above the Discussion. Its Files, Tasks, Projects,
Calls, and References show items associated with the contact itself (its `Contacts`
property, an @mention of it, or for a task a custom entity property that names
it), not everything associated with its company;
Files also includes attachments of emails with its address, and `Emails` /
`Recent emails` merge viewer-readable threads whose `Contacts` property names
the contact alongside address-matched mail. Contacts without an email still list
both their associated non-task files (sending no email-attachment participant
filter) and viewer-readable threads linked via `Contacts`. Verify both an empty
list and linked files and emails on desktop and phone.
Tasks and projects created from
a contact also reference its company. The side panel contains Activity and
References, with no empty Sharing section.

In workspace activity and a company or contact's embedded sections, clicking a
Task, Email, Note, Call, or file opens its authorized detail inside Customers.
The CRM sidebar stays in place and the breadcrumb shows the source view, record
trail (when present), and selected item, without section labels such as Tasks or
Files or an extra separator before preview titles. The current record breadcrumb
returns to the captured section and entry state. The item URL is nested under
`/app/companies` or `/app/companies/pipeline/<uuid>`. Typed record sections use
`/<record-type>/<record-id>/<tasks-emails-or-calls>/<item-id>`, without
repeating the item type or a task's `md/task` suffix. Redundant typed URLs for
these sections do not resolve. Workspace activity retains
`/<item-type>/<item-id>` and document metadata. Any other item opened from a
record (Overview notes and Recent emails, Files, or a reference in the details
panel on a tab that doesn't list its type, such as a task on Team or Emails)
keeps `/<item-type>/<item-id>`, with document metadata for documents, after the
tab it was opened from, so closing it returns to that tab.
Back and Forward restore the item and source; selecting the source breadcrumb or
closing the item returns to the source list or record with its entry state.
Reload keeps the selected item's URL. Shift-click uses the existing separate
split behavior; modified row clicks keep the existing split behavior. On touch,
the existing header and breadcrumb conventions apply without a new navigation UI.
Verify that tasks display their status and properties, not the Drive editor.
A file in Files (an upload or an imported email attachment) opens in its own
viewer, as in Drive; notes, tasks, snippets and skills open in the Markdown
editor. Verify a PDF, a Word file and an image render, never "This document
couldn't be displayed."

Links to the retired Databases views still resolve: a record's `/databases`
section opens the record, `/databases/<id>` and `/app/companies/database/<id>`
open the database itself, and a saved `databases` tab opens Companies.

Mentioning a company or contact with `@` in a document or task records it as a
reference of that record (removing the chip removes it) without sharing the
document, inviting anyone, or notifying the contact; channel and Discussion
messages record their CRM mentions when sent or edited. Open record lists
refresh after a CRM mention or a `Companies`/`Contacts` property changes. To
verify, mention a contact in a document, then check the contact's and its
company's References and Files without reloading; remove the chip and confirm it
drops out.

Company and contact pages have a **Discussion** section built from the same
message conversation as a document's Discussion: threaded replies, reactions,
attachments, and edit/delete from the message menu. `@` suggests the team's
members and agents. A message's copied link is the record URL
`/app/company/<uuid>?comment_id=<message>` (or `/app/contact/…`); opening it, or
a CRM discussion notification, scrolls to and highlights that message. The
scroll waits until the header and the Pipelines cards above the Discussion have
loaded, so cards that arrive late don't push the message out of view, and for
the messages themselves, however long either takes: unless you scroll, type or
press meanwhile, a slow Discussion still lands on the message when it arrives.
On desktop the record opens in Customers
with the message in the pane search `sN.crm-record.commentId`, which the next
record or list you open drops. On touch, a Customers record URL carrying that
search opens the record's own page, which scrolls to the message the same way
(on phones, a company's opens its Discussion sheet at it), and each new `seek`
scrolls to it again. A merged record's old link does the same on the record
that stays, also when another split already shows that record. A message that
reaches a record shown on another tab (a split already showing it, handed a link
or a Notifications row, or a phone's record page that is already open) brings it
back to Overview, which holds the Discussion, at that message. A company or
contact row whose newest outstanding notification is a Discussion one opens at its message
from any list, on touch too, and a desktop shift-click on it hands the message
to a split that already shows the record.
Deleting a thread's first message deletes the thread.
On phones, company Overview replaces inline Discussion with the shared newest-message
card, avatar group, and View discussion action. Tap it to open a half-height Discussion
sheet; drag the handle or heading to full height, back to half, or down to dismiss.
Start a discussion opens an empty thread with keyboard focus. Typing expands to
full height and retains that height after the keyboard closes. The Add to the
discussion… input uses the same message composer on desktop and phone. The sheet stays in place
while the pinned composer rises above the keyboard. The company description keeps
its existing clamp, and desktop discussion remains inline.

The CRM sidebar collapses and expands like every other workspace's: `Hide
navigation`, `Show navigation` and `Cmd+.` animate it, and the choice persists
across visits. At narrow widths `Show navigation` slides it in as an overlay
that the backdrop, Escape or `Hide navigation` dismisses.
While the sidebar is collapsed, the split's **Close** sits before
`Show navigation` in every CRM header, including on a pipeline, a record and
CRM settings, and stays hidden when the split cannot close.
The sidebar's Records, Pipelines, and Lists sections collapse independently.
Drag their headings, or focus a Reorder control and use Up/Down, to save a
per-account local section order. Import, Export, and Settings stay in the footer.

**Pipelines** in the CRM sidebar hold company or contact entries, or free-form
rows in a generic pipeline, in the shared records editor. They have their own identity, ownership and sharing; their
storage does not appear as a separate database in navigation.
**New pipeline** is available as soon as the user belongs to a team; email
contribution consent is not required. Verify this with a newly created team
as well as an existing team. A member whose CRM access is turned off has no
**New pipeline**, and the sidebar's **Pipelines** section shows only when a
pipeline is shared with them.
Choose **New pipeline**, enter a name in the dialog's first row, pick
**Companies** (the default), **Contacts**, or **Generic** from the record-type pill, and tick
**Share with my team** to share it (unticked keeps it private). **Create
pipeline** or Command-Enter submits. Creating opens the pipeline's
editable table. Team members can edit shared pipelines; the creator owns them.
Anyone who can edit a pipeline can share it from the standard **Share** dialog.
Pick people or channels and an access level, and the message carries the pipeline.
The **People** list changes or removes their access. A teammate who receives a private
pipeline sees it in their Customers sidebar. The sidebar's pipeline list is read
again whenever Customers opens and when the app comes back into view, so a
pipeline an agent's code run or another device created, renamed, shared or
trashed shows then. A Customers pane already open and in view is not told: it
shows the pipeline once someone opens its link or mention, or reopens Customers. Only the owner sees **Team access**:
choose **Can edit** to share with the team or **No team access** to make the pipeline private.
Viewers see only **Copy Link**. **Copy Link** copies the pipeline's
`/app/companies/pipeline/<uuid>` URL, which opens it for anyone who has access;
pasted into an editor it becomes a pipeline mention, as does picking the
pipeline under **Pipelines** in the `@` menu (see
[CRM pipeline mentions](documents.md#crm-pipeline-mentions)). In the SDK,
`CrmPipeline.webUrl()` returns the same URL and a serialized pipeline carries it
as `url`, and `toMention()` gives the pipeline's chip. After creating, renaming
or sharing a pipeline, the agent points to it with the chip in Macro and with
the URL over MCP. A `PipelineEntry`'s
`webUrl()` (and serialized `url`) is
`/app/companies/pipeline/<uuid>/company/<id>` or `/contact/<id>`, which opens
the record from the pipeline; an entry of a generic pipeline links to the
pipeline. On mobile, team
access is in the **Team** tab.

Company pipelines include the read-only **Last Interaction** date field in their
schema, table, Sort and Filter controls. Existing company pipelines acquire it
once on opening; it is appended after their current columns. It matches Companies:
the latest eligible incoming or outgoing CRM email interaction, initially the
creation time for a manually created company. It does not track pipeline edits,
tasks, notes or calls. Renaming preserves its values; deleting keeps it removed.
Choose descending for newest first; the default sort is unchanged. Contact and
generic pipelines do not acquire this field. Record access controls the values:
without full company access, including hidden and private restrictions, they are
blank and behave as empty during server-side filtering and sorting before paging.
A failed legacy-schema upgrade leaves the pipeline readable and retries on a later
read. Verify that two simultaneous first opens create just one column. A
request's activity lookups (Last Interaction values and Company or Contact sort
ranks) share a 15-second budget that counts only the time spent in them; an
overrun fails the read rather than returning a partially sorted or filtered page.

A **Generic** pipeline needs no company or contact. It starts like a new database,
with one optional **Name** text column and no Stage, Owner or Revenue. Name is an
ordinary column, so it can be renamed, retyped or deleted; add any columns and
views from there. **Add entry** starts a row in place, with no record
form or stage requirements. **Import CSV** is not offered; **Export CSV** is.

In a company or contact pipeline, the first column is a required company/contact reference. Clicking a filled
reference, or pressing Enter on it, opens that company or contact; on desktop it
opens in place with the pipeline name in its breadcrumb (choose it to return),
and on mobile in its own view. Shift-click or Shift+Enter opens it in a separate
split on desktop. On both plain and Shift opens, a record already open in
another split brings forward and focuses that split instead of opening a
duplicate. The same applies to the reference shown as a
board card's or record panel's title. To change which record a row references,
focus the cell and press F2 or start typing; an empty reference cell opens the
picker on click. The same company or contact can occur in multiple rows in a
pipeline and can also belong to other pipelines. Each row has its own field
values; **Duplicate** copies a row into a new entry referencing the same company or contact. The reference column
can be renamed but cannot be removed or changed to another type. Stage, Owner,
and Revenue are pipeline fields; companies have none of their own. A people cell's picker, such as Owner's, lists the signed-in user first before anything is typed, by their Account settings name (their address when they have none). Use **Add column** or a column header's menu to customize
columns. A new pipeline's Stage options copy the team's default stages for new pipelines. Open
pipelines refresh other editors' changes periodically, skipping a turn while a
read or a write is still out; a local edit refreshes immediately after saving.
While an edit is saving, the page does not reload itself into a newer build and
a reload or close asks first; it also does not reload itself while a failed
edit's notice shows. A new sort or filter keeps the current rows and scroll
position on screen until its rows arrive; verify on a table scrolled right.
Every pipeline that tracks a company or contact also has **Outcome**: **Open**, **Won**, **Lost**, or **Declined**
(a deal the team turned down: closed, but not lost), independent of Stage. Edit it from the table, a board card, a record's Pipelines card, or
Add deal; select it in filters or board grouping like any other select. New
entries start Open. Existing exact “Closed won” and “Closed lost” stage labels
seed the outcome once, with the stages themselves retained.

A pipeline gets a **Projects** column only when someone adds one (**Add
column**, then **Change type → Projects**; CRM settings add none). Each deal's
Project then picks a task project with a task's Project field picker, shows on
the record's Pipelines card like any other field, and opens the project from a
filled cell; the project lists the deal under **Referenced by**, to viewers who
can open the pipeline.

**Revenue currency** (and the corresponding field for a migrated Amount column)
sets the denomination per entry. Existing amounts start on **USD**, and new rows
default to the team's **Default currency** in **Settings → CRM** (**USD** unless
an owner or admin changes it; changing it leaves existing deals on their stored
currency); no conversion is performed. Amounts display their currency code. Summary sums,
averages and extrema keep currencies separate; agent `FindPipelineEntries`
totals carry a currency code for the same reason. Outcome and currency options
are fixed. Changing an amount's name preserves its currency association. Agent
result cards show the currency beside each displayed amount, including the old
and new currencies when updating a monetary value.
A generic pipeline has neither field; it is a free-form table.

Money editors accept locale-formatted amounts and canonical dot-decimal input;
opening an editor retains the exact raw value. In a German browser, enter
`2.345,6789` and verify `2345.6789` is retained when reopening the editor.
Selecting Notes through Revenue currency and pressing Delete clears the optional
values while retaining Outcome and currency.

A pipeline page uses the database page's styling with one table and no table
tabs. Its header shows the name, edited in place by editors, a **Pipeline
actions** menu (**Rename** and **Import CSV** for editors, **Export CSV** for
anyone who can open it, **Trash pipeline** for the owner) and **Share**. The
toolbar below has **All records**, the pipeline's stored views and **New view**
(Table, Board, or Timeline), plus Group by (boards), Filter and Sort, then **Add deal**
(company pipelines) or **Add contact** (contact pipelines) for editors. It opens
a dialog titled **Add deal** (or **Add contact**) with the pipeline's name in a
chip beside it and Close. Below the header, each field has its label stacked
above a full-width bordered box: **Company** (or the contact column) first, with
a **Find or add a company…** (or contact) search, then every pipeline field with
the table's own cell editors (unset ones read **Empty**). The body scrolls while
the footer stays pinned with **Cancel** (Esc) and **Add deal**. Select
fields other than Outcome and currency can create a new option. Typing in the
search highlights its first row, as the timezone picker does, so Enter picks it,
including **Add company “…”** when nothing matches; a row reached with the arrow
keys stays highlighted while the records reload, and the Enter that confirms an
input method's text picks nothing. The list is as wide as the search, or as
its widest row, up to the screen's edge. In its rows and in the chosen record,
the detail beside the name takes only the room the name leaves, so a short name
stays whole and a long one is cut only once its detail is gone. Choosing a
record, or **Use suggested company**, moves keyboard focus on to the first
field (Shift-Tab reaches **Change company**); **Change company** and **Choose
an existing company** return it to the search. A refused submit marks the
field it is about (`aria-invalid`, or for a pipeline field a labelled group
described by the message), scrolls it into view and focuses it. A new
record's name, email, domain or company shows its message under the record's
box, and a deleted option under its field. Missing stage fields are listed
above the buttons, outside the scrolling fields, and the list and marks
follow the values until the next Add. A required field the form doesn't
show and a refused save are named there too, with focus on **Add deal**. An
edit clears only a refusal it can fix. Phones leave focus alone and only
scroll. Choosing **Add company “…”** creates the
company with the row: a searched domain fills the domain and the name. **Add contact “…”**
works the same way. A new company may omit its domain. A new contact accepts a
full email address and an explicit company choice, including a name-only company.
Its company chooser, shared with New contact, lists the Quick Access companies
whose name or domain holds every typed word, in any order, then the server
search's matches beyond them, as Merge with… finds them, each company once.
Tab reaches the chooser, and Enter, Space, ArrowDown or ArrowUp open it with
its search focused; picking or Escape returns focus to it. An email-domain
match offers **Use suggested company**; accept it or select a different company
before submitting. Editing the email keeps that explicit choice.
Focusing the suggestion reveals its full name; Enter accepts it without submitting
the form, and closes the tooltip without a browser error.
**Add deal** stays disabled until a record is chosen, and Command-Enter submits.
Use **Stage requirements** in the toolbar to choose a single-select stage field,
a stage, and the editable fields required to enter it (excluding the stage field,
formulas, relations, and read-only fields such as **Last Interaction**). Save one stage at a time; unchecking
all fields removes that rule. Renaming a field or stage keeps the rule. Deleting
one removes its corresponding requirements. Remove requirements before changing
a referenced field's type or deleting options from a required field. Existing
deals stay in place when a rule is added;
entering that stage or editing its required fields validates the final values.

The Add deal form marks the selected stage's required fields **Required** and,
on submit, marks each missing one and names them above the buttons. Empty text and empty selections are missing;
zero and an unchecked checkbox are valid values. The record and field edits stay
in the form after a refusal. An open form follows stage renames by identity; if
its selected stage is deleted, it asks for another value while keeping other edits.
Deleted fields leave the draft submission. Board moves, timeline group moves, table edits, agent tools and CSV imports
use the same server rule; a rejected operation batch saves none of its edits.
Verify by requiring Revenue for Negotiation, trying a move with no Revenue,
filling Revenue, then retrying; also rename the field/stage and repeat. Check the
form on desktop and mobile, including correction after a rejected submit.

The form makes one row with every value set. A board lane's **New record** opens
the same dialog with the lane's stage filled in. A timeline's **New record here**
or range-drawing gesture also opens the form, preserving the chosen date range
and the group stage when one was selected. The table's blank row at the
bottom still adds a row inline, once its Company or Contact is set. On mobile
the dialog is a bottom drawer. To verify
the person picker, choose an **Owner** in the dialog: its menu must accept the
click.
Stored views are everyone's and are written through the pipeline, so changing one
changes it for all viewers. All records keeps its filters, sort and layout in
the current browser, separately for each pipeline. Choose a sort from **Sort**
or a table column's menu, leave through Home and reopen Customers, then reload:
the property and direction stay selected. Another pipeline keeps its own settings.
Named table and board views retain their shared settings through the same walk.
A saved-view change blocked by a busy pipeline uses the existing failure toast:
**This view is busy. Try again in a moment.** The view restores its saved settings
and reloads; choose the setting again to retry. A failed view delete reports through
the same failure toast (not a duplicate inline error), restores the view, and
returns selection to it unless you switched views. Verify that the rejected change
leaves the stored sort untouched and that the same change saves once the pipeline
is available.
Ask Macro's `ListPipelines` includes saved view IDs, names and current sort keys.
`EditPipeline.viewSort` replaces one named view's sort using existing field names;
`sort: []` clears it. A sort-only edit preserves filters, layout and board grouping.
Deleting fields or options in the same edit still cleans their references; sorting
by a field being deleted is refused before any changes. Only a pipeline editor
can make this shared change. A concurrent table change is refused
so an older filter cannot overwrite a newer one; reread before retrying.
All records has no server-side saved-view ID. A null `viewId` is refused with a
message to choose or create a named view in the app; the agent must explain that
it cannot change the browser's personal setting. Verify the returned saved sort,
reopen the named view, and check both the order and its unchanged filter.

For SDK/code-mode calls, list `(await pipeline.table()).views()`, read each view's `detail()` to choose the named view, and call `pipeline.setViewSort(view, [{ field: "Stage", direction: "descending" }])`. Pass `[]` to clear it; read `view.detail()` afterwards to confirm. All records is a personal browser preference and has no saved view handle.

A board can move a
card to another group from its card menu or by dragging, which sets the row's
grouping cell. Stored boards restore card order after a reload and keep each
view's positions separate. Switching boards during a save clears the previous
board's temporary drag placement; the save still completes on its original board.
Card titles wrap long company/contact names, and
visible fields show their labels above full-width values; unset fields show a
dash. Click the title to open its record, edit a field inline, or use the grip
at the top right to drag the card with a mouse. On touch screens, swipe
horizontally between lanes and use the card's Move menu to change groups; the
tap that picks a group presses nothing on the card that takes its place.
After a Move-menu move, keyboard focus stays on the moved card's Move button.
Views cannot be reordered yet. The selected view is remembered
per pipeline. To verify a board, move a card between lanes and within a lane,
reload, and confirm its group and order; also check click-to-open and field
editing in light and dark themes, and on a phone tap a Move choice and confirm
the card that takes its place opens nothing. From the keyboard, pick a Move choice
and confirm focus is on that card's Move button in its new lane.
**Trash pipeline** asks for confirmation (**Trash**), then removes its table from
navigation without deleting the linked companies or contacts and returns to
Companies, with keyboard focus on that split on desktop. Closing the
confirmation or the import dialog any other way returns focus to **Pipeline
actions**, on desktop and touch. A trashed pipeline is never purged: its owner
finds it in **Settings > CRM**'s **Trash**, after the removals, as its name and
"Pipeline · Trashed <date>" (`GET /crm/pipelines/trash`, the owner's own in
the current team, most recently trashed first, at most 100; SDK
`crm.pipelines.listTrashed()`). **Restore** (`PUT /crm/pipelines/{id}/trash`
with `trashed: false`, owner only, as trashing is) puts it back in the
sidebar's list at once, in the server's order, and reads both lists again;
keyboard focus moves to the next pipeline's **Restore**, or back to the same
one when the restore failed. A pipeline that has left the Trash or the
viewer's hands says "This pipeline is no longer in the Trash." and reads the
Trash again. To verify, trash a throwaway pipeline, restore it from Settings
with Customers open in another split, and confirm it is back in the sidebar
without a reload.

**Export CSV** downloads every row: `Company` and `Domain` (or `Contact` and
`Email`), then each pipeline column by name, with people as emails. **Import
CSV** reads the same shape, so an export imports into another team's pipeline.
Rows match companies by domain and contacts by email, creating missing ones
(personal domains such as gmail.com cannot be created); other headers fill the
pipeline columns of the same name, adding missing custom select options. Monetary
amounts and currency codes occupy separate CSV columns; omitted currencies
default to the team's default currency, and unsupported currency or Outcome labels refuse the affected
row. Outcome exports and imports as Open, Won, Lost or Declined. A record
the pipeline already had is not added again, so retrying an interrupted import
adds only what is missing; several rows for one new record add separate entries
(deals), as an export of such a pipeline lists them. Relation and non-person entity columns are skipped,
and a value that does not fit its column is left empty. The preview counts those
values apart from skipped rows and phone numbers. Stage-validation refusals
are isolated to individual entries: valid rows continue importing, and the result
lists each refused entry by its import position, domain or email, and missing fields.
Use **Add deal** or **Add contact** to correct and add a refused entry, including a
second deal for a company whose valid entry was imported. Reimporting skips records
already present in the pipeline.

Contact CSV imports reserve Phone, Phone number, Mobile, Mobile phone, Work phone, and Telephone (case-insensitive) for the person's numbers. Commas or semicolons separate multiple values; include country codes. Invalid numbers, by the phone field's rule, are left out while the person and valid numbers are kept, and the preview counts them as invalid phone numbers. Numbers past ten in one row are left out the same way and counted separately. These columns do not create pipeline fields. Both browser and agent CSV imports append numbers to existing people. The external CRM record import currently receives no phone values.

Agent CSV imports report ambiguous contact emails as unresolved records with an
actionable reason and continue the valid rows. They never create another contact
for an ambiguous email; select the intended contact by ID when adding it to the
pipeline. Storage and authorization failures during lookup still fail the import.

CRM lists are currently disabled by `enableCrmLists` (default `false`). The sidebar
Lists section, list editor, and company membership controls only mount when enabled.
Existing list data is preserved; a restored list view returns to All companies while
disabled. Saved filter views remain available.

When enabled, lists are personal, team-scoped collections of explicit company IDs, persisted through
saved-view storage separately from saved filter views. `New list` opens a name and
company picker; `Edit list` changes membership or deletes the collection. An empty list
must not show every company. The picker browses up to 500 recent companies. Canceling
never saves the draft. Saving only closes the dialog after the server succeeds.

Company detail pages show a **Lists** section in the right panel, with current
personal list memberships as chips. **Manage lists** expands a searchable checkbox
picker. Checking or unchecking saves immediately and refreshes the CRM sidebar's
membership counts. Changes are disabled while saving; failures show an inline retry
message and keep the last saved membership. With no lists, create one in the CRM sidebar.

Desktop `New` → `Company` uses the existing creation dialog. `Import` previews a CSV with a
`Domain` (or `Domains`, `Website`) column and an optional `Name` or `Company`
column, such as a Companies export (up to 10,000 rows, at most 5 MB). Each row
takes its first valid domain; rows without one or repeating an earlier domain are
skipped. **Choose file** opens the CSV picker; the selected filename appears
beside it (wrapping on narrow screens), and **Change file** opens it again.
Cancelling the picker keeps the selection. The explicit Import button writes the
previewed companies four at a time; domains the team already tracks count as
already in the CRM. Partial
failures retain only failed rows for retry. Stage, Owner, and Revenue live on
pipeline rows, not companies: when the file has values in those columns and
pipelines are available, a picker chooses where they go: **New private
pipeline** (the default) or **New team pipeline**, either named after the file,
or any company pipeline you can edit. The import adds one row per company with a
value (missing Stage options are added; owners match by email) and offers **Open
pipeline** after. If that step fails, importing again reuses the same pipeline
and adds only missing rows. A pipeline's own **Import CSV** also takes a
Companies export. Use preview
and cancel for browser checks against hosted dev data.

The sidebar's **Settings** (named `CRM settings`, as Calendar's sidebar
**Settings** is named `Calendar settings`) shows CRM settings in the Customers
pane under a **Settings** title, in place of the open list, pipeline, or record,
and highlights its sidebar item. The back arrow (**Close settings**) returns to
that same list, pipeline, or record; picking
another sidebar destination, or browser Back, also leaves settings. On touch
the back arrow is the only control in the header. It is the same page as
Settings > CRM, with the same member and admin permissions; check both roles.
Proven denial closes these in-workspace settings and hides their sidebar entry;
individually shared pipelines remain reachable. Members without CRM access keep
their email contribution controls in **Settings > CRM**. Revoke access while that
separate settings page is open: **Default stages for new pipelines**, **Deals**, and **Email sync** disappear while
contribution settings remain usable, including the owner’s excluded-thread list
and email mentions. Open an excluded thread and remove its exclusion while CRM
access is denied; no CRM record data is required. Restoring access returns
the default stages, Deals, and Email sync.

Company and person overview headers show **Team**, using the sharing dialog’s
visibility badge. It describes record access, not email contribution; archived
records also retain their separate **Archived** status. A company’s **Email blocked** action opens the Blocked domains section in CRM settings and focuses its add field when a team domain block or legacy veto applies. A person whose company has the legacy sync veto shows **Email blocked**; a personal-address veto never blocks other senders on the same provider.

CRM access does not require contributing email. The banner **Your emails aren’t
contributing to CRM** shows while none of the member's own connected mailboxes
contributes and opens **Review and opt in**. By default, **Your email
contribution** shows the connected primary mailbox and its status, with **Share
my emails with CRM** (or **Stop sharing my emails**) beside it; on phones the
button wraps under the status. When `enable-crm-multi-inbox` and the server's
`multi_inbox_available` gate are both on (or an additional personal mailbox is
already shared after a flag rollback), **Your email contribution** lists one row
per connected personal mailbox with **Share** / **Stop sharing** per row, and
team admins or owners also see **Shared inboxes** below it (without subtext) for
promoted shared inboxes they are connected to or that are already enrolled for
the team; any team admin or owner can stop an enrolled shared inbox even when
not connected to it. **Shared mailboxes** badges promoted shared inboxes with
`Shared inbox · <status>`. The line above **Your email contribution** says what
opting in shares and asks the member to review **Blocked domains** and
**My blocked domains**, below it, first. Opt-in shares full content from all available
historical and future messages, excluding blocked threads. The same controls
are in CRM settings and **Email contribution settings** on a company. A
changed or reconnecting mailbox requires a fresh review; a disconnected mailbox
cannot opt in. While sharing is off and no mailbox is linked, the row reads
**No email connected** with a **Connect email** button. It closes the privacy
dialog, if one is open, and opens the app's add-inbox provider picker; in
**Settings > CRM** it opens the picker directly. Once a personal mailbox links, even in
place without a reload, the view rereads settings and shows it with sharing still off until the
member opts in.

When selective contribution is enabled, a single-mailbox overview holds **Change**
and, while sharing, **Stop sharing my emails**. In **Settings > CRM**, **Change**
opens **Change email sharing**, which lists **Selected by rules**, **All eligible
email**, and **Sharing off**, marks the option in use **Current** without an
action button, and keeps **Review and opt in** reachable only when switching to
all eligible email. **Sharing rules** sits below **Your email contribution** and
above the blocked domains and excluded threads only while sharing is selected by
rules, with **Edit** in its header and **Edit JSON**, **History** and **Preview
counts** under the list; in all-mail and off modes it is hidden, and **History**
appears in **Your email contribution** when history exists (or failed to load).

With the flag on, the opt-in banner's **Review and opt in** opens **Share your
email with CRM** instead of the settings dialog: **Share all mail** (the button
of that name turns sharing on) or **Choose what to share**, which turns the button
into **Next**. A stop keeps the policy's selected mode and rules, and the legacy
consent switch (`set_consent`) refuses to enable all mail over them (the
`crm_email_consent_10_legacy` trigger raises 55000), so from there **Share all
mail** sends the policy's `enable_all`. Without rule authoring `enable_all` is
refused too (403), so the button is disabled and the dialog says saved rules keep
sharing off until rule editing is available; Settings drops **Share** (primary,
multi-inbox, shared-inbox and legacy rows) on such a mailbox and shows that reason
as its status. **Choose what to share** is preselected while selected sharing is
active, or while sharing is off with domain or address rules saved; otherwise
**Share all mail** is. The options wait for the policy behind a skeleton, so the
default never changes once shown; when they arrive after the dialog opened, the
chosen one takes focus (desktop) unless focus has left the dialog. Its **Review** link closes the dialog, and the
**Email contribution settings** dialog when it opened from there, then opens
Blocked domains. In **Email contribution settings** on a company, **Change** (on
the primary row or a multi-inbox row) opens the same dialog stacked over the
settings rather than settings pages nested in it; **Cancel** and Escape return to
the settings with focus back on **Change**, as does every exit but **Review** on
desktop. **View rules**, on a mailbox the member can't author rules for, still
opens the read-only page. **Choose what to share** lists the companies from
`GET /crm/email-privacy/policy/correspondents`, grouped **You write back and
forth** (ticked when the picker first opens), **Only they wrote**, **Only you
wrote** and **Automated and newsletters** (folded), 30 rows and then **Show 20
more**. A ticked company covers everyone at it, so its people are greyed; untick
it to pick people. The search field filters the list and adds **More from your
mail** from Mail's correspondent search (people the member wrote to, including
people at a listed company beyond the ones its row shows, but no colleague at a
domain the read's `internal_domains` names, so it waits for the read); a typed or
pasted domain, address, URL, `mailto:` link or `Name <address>` offers **Add …**,
and a pasted list adds each entry it can and leaves the rest in the field. The
member's own address, colleagues (an address or domain at or under one of the
read's `internal_domains`, or a domain above one), team and personal blocked
domains, and a domain the server refuses as a rule are marked inline (entries
wait for the correspondents read), and **Save and share** stays off while the
field holds one. An entry the picker knows it refuses is never offered as
**Add …** and is marked once typing pauses (at once on Enter), so typing on
through a refused start doesn't flash it; one that matches a listed row is found,
not refused, and **Add …** waits while the correspondents read loads. A domain
the server refuses is marked on Enter; a half-typed address is marked on Enter
or when focus leaves the field. Colleagues never start ticked, saved rules included, and ticking a row
that names them, or a blocked domain, shows why without holding **Save**. The
server refuses an address or domain rule naming colleagues (validate, save and
preview); the broad warning is left only for the member's own address on a
personal provider. An entry the check couldn't reach stays in the field with
**Couldn’t check that. Try again.** Saving replaces the policy's domain and
address rules (`replace_rules` with the pinned policy token) and keeps every other
rule kind as it was, whatever the current mode. A save refused because sharing
changed elsewhere shows **Reload**, which rereads the policy and starts the
picker again. **Edit** in **Sharing rules**, and **Set up rules** or **Edit** on a
mailbox's **Change email sharing** page, open the picker as **Edit what you
share** on the saved rules whenever any are saved, also while sharing is off or
shares all mail. Only while selected sharing is active does an unticked saved
company read **Stops sharing your threads with them. The company stays in CRM.**,
does Save stay off until something changes, and is it labelled **Save**;
otherwise **Save and share** turns sharing on with what is ticked. **Back** from
the picker returns to step one with focus on the chosen option (desktop).
Saving from Settings returns to the overview.
In multi-inbox mode, each manageable row holds **Change** (and **Stop sharing**
while active), omitting the standalone overview rules card and instead showing
that mailbox's active rules, **History**, and **Preview counts** on its
per-mailbox **Change email sharing** page (`link_id`-scoped). **Edit JSON**,
**Preview counts**, and **History** open separate settings pages, including inside
the phone settings sheet. Opening these pages never initializes consent.
**Save and share** validates the JSON first and shows server validation problems,
limit refusals and warnings inline (including malformed or unrecognized rule
shapes, which `POST /crm/email-privacy/policy/validate` rejects with a JSON
validation message rather than a raw HTTP status); valid canonical rules replace
the active policy. A rule without a `kind` is refused before any request, on
Save and on Preview alike, with **Rule N needs a kind field.** **Rule format**
shows the five JSON selector shapes with their required `kind` tag (`thread`,
`address`, `contact`, `domain`, `company`). **Rewrite**, beside **Rule format**,
opens Mail's inline AI instruction row under the editor (Enter sends, Shift+Enter
adds a line, Escape closes): Macro asks a tool-free structured completion for
changes to the current rules, never a whole new list, and the app resolves
people, companies and threads by name, address, domain or Mail search through the
same CRM and search lookups an agent uses (threads only in the mailbox being
edited). A name matches only records carrying each of its words whole; among
several, the one record named exactly that is picked, but for people and
companies only by a full name (two or more space-separated words), so a first
name alone never picks. A name
with no match (also when removing) or several matches, more than 20 lookups, or
more than 5 people by name (a name search reads the team's contacts; an address
is indexed) stops with the reason and changes nothing; ids are copied only from
the current rules. The result goes through `POST /crm/email-privacy/policy/validate` and replaces the
editor text as an edit (undo takes it back) only when valid; a refusal shows the
server's message in the row and leaves the draft. Nothing is saved or previewed:
**Save and share** still decides. **Cancel** or the back link drops an unsaved
draft, so the editor reopens on the saved rules; **Preview counts** and **Rule
format** keep it. There is no separate Validate button or visual
rule builder. Contact and company rules follow current records;
company rules include current company domains only, so add people with contact
rules. A matching rule shares the whole thread, including past and future
messages, subject to exclusions, but only people matching a selected address,
contact, domain or company become or update CRM records from that mailbox;
other participants, and thread rules, create none.

After a conflict, the draft stays visible and saving is disabled. **View current
rules** loads the current policy for comparison; explicitly acknowledge that
review before making a new save decision. Preview reads do not start work:
**Run preview** explicitly starts it. Complete counts describe one snapshot;
partial/running counts are lower bounds, and stale or unverified counts are
hidden. History attributes changes to the verified member or their agent and
opens immutable saved JSON separately. With the selective gate off, all-mail
members retain the existing controls; selected contributors can still inspect
rules/history and withdraw with the single **Stop sharing my emails** action.

Any member can add a team domain; only team admins/owners can remove one, and
only they see **Remove** on **Blocked domains** rows. A long domain wraps beside
**Remove** instead of pushing it onto its own line. Archiving a company lists its domains there until it is restored. For admins,
archived companies' domains are grouped under one note above those rows and get
**Open company** (where **Restore** is) instead of **Remove**;
shift-click opens it in a new split, and a company already open in another split
is brought to the front instead. Members, who can't see
archived companies, get a plain row. A remove refused because the company was
archived meanwhile says the same in its toast, and the row then shows the
archived company. Personal domains affect
only that member's mailbox. Domains include subdomains;
a blocked participant in To/Cc/Bcc or the sender excludes the whole thread.
Blocking hides previously shared matching threads on subsequent CRM reads.
Another teammate's permitted copy may still appear when only a personal block
applies. While **Stop sharing my emails** is in flight, the contribution row
reads **Stopping sharing…** (with **Primary mailbox · Stopping sharing…** in
selective mode), the editor's notices (**Rules saved…**, rule warnings,
errors) are hidden until the stop settles, and the button reads **Stopping…**,
keeping the row out of **Sharing off** until the server confirms and restoring
the active sharing state if the request fails. In multi-inbox mode a mailbox
or shared inbox row reads **Stopping sharing…** and its **Stop sharing**
reads **Stopping…** the same way, even when the lists refresh before the
server answers. Once confirmed, in selective mode **Stop sharing my emails**
and a mailbox or shared inbox row's **Stop sharing** open that mailbox's
**Email sharing stopped**, with focus on its **Back to CRM** unless the person
moved focus elsewhere meanwhile, which then offers to remove what only it
added (below), returning focus to **Back to CRM** when that question closes;
with **Keep**, company/contact
records, references, pipelines and archive state remain intact.
Both **Team** and **Me** email tabs honor consent and exclusions; when
`enable-crm-multi-inbox` is active, **Me** matches all of the viewer's own
connected personal mailboxes rather than only their primary link. Normal inbox
access remains available.

The **Email sync** section retains **Keep personal emails out** (on by default).
With it off, eligible mail sent to a personal-provider address adds a contact
without a company only when no same-team identity exists; otherwise sent and
received mail refresh the unique existing contact without changing its chosen
company. A selected company with email sync disabled suppresses interaction and
source updates while preserving the manual record. Both paths require the
mailbox owner's exact-primary contribution consent and eligible stored history.
Manual add-email and company link/switch remain available without consent and
never enable sync or enroll a mailbox. In the contact company picker, later browse or
search pages append to the visible companies as the end scrolls into view (or
with PageDown on desktop). A failed page shows Retry options and waits for it. Selecting a company keeps singleton
replacement and the separate Go to action unchanged. On phones, letters typed
while the picker's sheet opens land in its search (`PickerSheet.Root`
`carryTypedText`; iOS holds them in the keyboard stand-in until the search
mounts), and a company that can only be removed opens a dialog with **Cancel**
beside **Remove company**. Vendor, brand, bulk-sender (including subdomains of bulk-sender parent domains) and automated-sender (`noreply@`, `notifications@`, no-reply subdomains) filters still
apply. Turning the filter back on stops future
capture without deleting contacts. **Blocked domains** is the single team list
in CRM settings and the privacy
dialog. Any member adds a domain; only admins and owners remove one. Blocking
or unblocking never archives or restores records.

Blocking a domain equal to or above an affected mailbox's domain is refused:
team exclusions protect every member's primary mailbox plus any opted-in
secondary or enrolled promoted shared inbox, while personal exclusions protect
your own primary and opted-in secondary mailboxes. The reason appears below the input,
which keeps the typed domain for correction. Company-domain reasons explain
that colleagues on the mailbox's own domain are already excluded from CRM;
personal-provider reasons explain only that the block would hide all of the
mailbox's email. Existing matching entries show the same note beside the entry
and retain **Remove** with its usual permissions. Nothing is removed automatically.
Company email-sharing off and archive also refuse the same whole-mailbox exclusion.
Verify both scopes, an exact and parent domain, an allowed child or unrelated
domain, and removal of an existing warned entry at desktop and phone widths.

Contacts without a company add no CRM thread-access grant. Archiving one
suppresses its team's CRM-derived grant; independent ownership, delegation,
sharing, and other eligible team grants still apply. Verify consent, withdrawal,
team/personal exclusions, retry behavior and scrolling for ordinary members and
admins on desktop and phone. Use owned local fixtures for all sharing mutations;
hosted data is read-only for verification.

`Export` opens options for companies. Choose Current view
(respects filters/search) or All records across views (each visible record once), then
select CSV columns. Company exports include optional custom properties. `Prepare export` fetches every page and shows a count and three-row preview;
it does not download. `Download CSV` saves the prepared snapshot using the selected
columns. Changing scope requires preparing again. Cancel stops preparation. CSV uses UTF-8,
quoted fields, original date timestamps and spreadsheet formula escaping.

The existing CRM New menus use icons and muted descriptions for Company, Contact, and Pipeline. Pipeline availability and permissions are unchanged.

For loading diagnostics (span names in the
[observability guide](observability.md#navigation-and-view-phases)), switch
sections and reopen a record: each restarts the `crm.company` / `crm.contact`
flow, and disabled sources must not leave it waiting once metadata is ready.
Traces hold opaque record ids and section categories, never names or addresses.
Metadata errors may cancel the detail flow when the outer error panel replaces it.

### Remove what a mailbox added

After **Stop sharing my emails** succeeds, the member is asked **Also remove the
N companies and M people only your mailbox added?** with **Remove** and
**Keep**; nothing is asked when the counts are zero. A person qualifies when
every source of theirs is that mailbox, a company when all of its people
qualify; a record anyone edited, commented on, put in a pipeline or created by
hand stays, as does a company someone turned **Email sync** off for, and a kept
company keeps its people. Only an admin or owner can lift an archived company's
exclusion, so archived companies qualify only for their removals; archived
people without a company qualify for anyone.
**Remove** sends the preview's revision; if the records changed since, the
dialog shows the new counts with **What this mailbox added changed since you
were asked.** and removes nothing until confirmed again. A removal whose answer
was lost retries with the same request key, so it never removes twice, even
once the removal left the mailbox unlisted. A member
denied CRM access is not asked.

Owners and admins get **Shared mailboxes** in **Settings > CRM**: every mailbox
that shares or once shared, with its address, a dot for **Shares with CRM** or
**Stopped sharing**, and a **Remove** (named "Remove what <address> added",
the same on phones) that spins while the counts load. Its confirm
names the mailbox, has no **Keep**, and adds **This also
stops sharing from this mailbox.** only while it still shares; removing then
stops it and sends its owner a notification that opens **Settings > CRM**. When
the removal takes archived companies, either confirm adds **This includes N
archived companies. Mail from their domains can add them again.**; a restore
brings them back archived, with **Email sync** off.

Removed records sit in **Trash** in **Settings > CRM** for 30 days (members see
their own removals, admins every one), then `deleted_item_poller` deletes them.
The pipelines the viewer trashed are listed after them (see **Trash pipeline**).
**View** lists a removal's companies (with their people counted on them) and
people without a company, archived ones only to admins, and says how many
records it doesn't list; **Restore** brings one back, **Restore all** the rest,
listed or not. A deletion restores only for whoever holds the team's
`delete_records_role` (admins and owners when unset): for anyone else its
Restore all (list and View) and each Restore are disabled with "Ask a team
owner…" (or "admin or owner") as tooltip and description, as Archive does. A
refused restore (`deletion_permission_required`) says the same rather than "no
longer in the Trash", and reads the team settings again so Restore turns off.
Anything CRM has again by domain or address is not restored: it leaves the
Trash with the rest, and the toast counts it. Sharing again leaves the Trash alone. Removal never
changes the blocked domains. The SDK has the same through `crm.sharedMailboxes`
and `crm.trash`. A removal or restore reads pipeline rows again at once, as an
archive does, rather than at the open pipeline's next poll: verify a restored
company's row gets its Last Interaction back without a reload.

On a local stack, seed sources for a mailbox, stop sharing, remove, and restore one
company and then all; use made-up `example.*` domains and never a real mailbox.

Deleting companies and people uses the same Trash, without a mailbox:
`POST /crm/record-deletions/preview` counts the named records, a company's
people, the pipelines with an entry for one of them, records with a discussion,
and the Team companies' domains a block may take; `POST /crm/record-deletions`
(GraphQL `deleteCrmRecords`, SDK `crm.trash.previewDeletion` and
`deleteRecords`) commits it against the preview's revision and request key, and
with `blockDomains` adds those domains to the blocked domains, tagged with the
deletion. Only the person's own session commits one: like a record visibility change,
the route answers 403 `confirmation_required` to anything CRM's `by_program`
counts (an agent, a routine, a code-mode request, an API key or MCP token, an
internal caller, a bot). GraphQL `deleteCrmRecords` gives the same answer
unless DSS put `graphql_crm::PersonSession` in the request's data, which it
does only for that session, and the SDK's `deleteRecords` is `@agent-exclude`
and `@mcp-exclude`. Agents may still preview, and ask for a deletion with a
`crm_deletion` review (below). One deletion takes at most 5,000 companies and people, the companies'
people included (`deletion_too_large`). Pipeline entries naming a deleted record
stay in their pipelines while it is in the Trash and read "Unknown company" /
"Unknown contact": an entry keeps only the record's id, and its name comes from
the live record. Only `team_crm_settings.delete_records_role` (admins
and owners by default) deletes or restores a deletion. Restore lifts the blocks
of the companies it brings back; purge keeps the rest as ordinary blocks, and
blocking the domain explicitly clears the tag. A deleted record CRM has again by
domain or address stays in the Trash when restored, and the restore's
`conflicts` say which and why. A fully restored deletion leaves the Trash but
keeps its request key until it would have been purged, so a retry answers with
the first deletion and deletes nothing. A deleted record's discussion waits in
the Trash under `crm_company_removed` / `crm_contact_removed` (readers treat
those as no parent), comes back with the record, and is deleted with its
mentions once the Trash copy goes. The Trash lists a deletion as **Deleted by**
its author. Everyone who could see a deleted company drops it and every person
it took from their open lists, as when it is made private; the deleter's own
private people at it are sent to the deleter alone. A person archived on their
own at a company that wasn't leaves admins' lists at their next sync.

A deletion never takes what the deleter can't see. A person private to
someone else stays when their company is deleted: they keep their visibility,
lose the company, and the preview, counts and Trash leave them out; their
owner's open views of them update. If someone without a company already has
that person's address, or two of them share one, the deletion is refused like
one naming a gone record, as moving the person out by hand would be; so is one
that would leave more people than a deletion may take. A named person under a teammate's
private company is refused the same way. Each Trash copy stores the member it
is private to (`crm_removed_records.user_id`: the private record's owner, or the
private company's for its people, kept in step with the company's
visibility). The list, **View** and a restore's answer leave out other
members' private copies, counts included, unless the caller made the removal
(they saw every copy when they did), and a removal of only those isn't listed
or restorable; **Restore all** still brings them back, private to their owner.
Once the owner leaves the team, their copies count as Team. A private person
whose company became private to someone else while they were in the Trash
comes back without it, as a deletion of that company would leave them: a
contact read needs both, so under it no one would see them.

The web offers **Delete** behind `enable-crm-record-deletion`: after **Archive**
under a record's name on Overview (an icon alone on a phone; disabled with a
tooltip for a role `delete_records_role` leaves out), and in a CRM row's menu and
the selection toolbar for any companies and people, archived or not, shown to
the role `delete_records_role` allows (`createRecordDeletionPermission`, which
reads the team's CRM settings for an admin or owner who can use CRM wherever
those menus mount, and offers Delete to no one until they are read; a failed
later read keeps the last answer; the server refuses the rest with
`deletion_permission_required`, and the refusal reads those settings again so
Delete turns off). It previews, then confirms with the counts
(`createDeletionPrompt`, `DeletionSummary`); **Block mail from** starts checked
when mail sync added one of the companies, and the person's choice survives the
new counts after a stale preview. An unanswered Delete retries with the same
request key, which the server replays as first sent, so the choice stays
locked, and the confirmation says why, until new counts bring a new key
(`unconfirmed`), through any other refusal in between. Records already gone
(`unavailable`) or a caller that may not delete (`permission`, which includes
`confirmation_required`: an account manager's session, or anything but the
person's own) close the confirmation with a notice. After a deletion from a record's page, a row menu or the
toolbar, every split showing a deleted company or person goes back past them,
to Companies or People when nothing came before, and they leave every split's
history (`leaveDeletedRecords` over the shared `leaveDeletedEntry`, matching
the record routes' `block:<type>:<id>` claim). What the deletion changed reads
again (`refreshAfterRemoval`) only after those pages have left, so a deleted
record's reads are dropped instead of fetched again. A deletion the queue sent
later knows only the records it named. When nothing was deleted, focus returns to
**Delete**. A removal, deletion or restore that can change a domain block
reads `crmKeys.emailPrivacy` again (`blocksChanged` in `refreshAfterRemoval`), so
an open Blocked domains list follows it.

An agent asks to delete with a `crm_deletion` review (`PresentReview` or
`execution.reviews.create`: one draft naming 1–500 records, optionally
`blockDomains`). Before the review is saved, the harness
(`code_mode::reviews::crm_deletion`) previews it as the review's acting user
(`CrmTeamReceipt::for_user`, `MailboxRemovalService`), so the stored counts hold
only what that person can see; a teammate's private record, or a role
`delete_records_role` leaves out, refuses the review without naming a record.
`enable-crm-record-deletion`, read for the person through `crates/feature_flags`
(`crm_core::mailbox_removal::deletion::DELETION_FLAG`), gates presenting and
approving. Only the card approves one, and only from the person's own session
(`CardCaller::PersonSession`, `is_human_session` as CRM's Delete judges it): an
API key or SDK or MCP token of theirs is refused, as is `DecideReview` from
chat. Approval deletes in-process as that person with the stored revision and
request key, so the Trash lists them under **Deleted by**; a stale preview is
counted again with a new key, and the item waits with the new counts and a
note. A CRM error leaves the draft `unconfirmed` with the same key: approving
again replays the deletion if it went through, and the mail-block choice holds
until then, as in Delete. The route's refusal of programs stands: a routine can only present
a review for its owner. Spans: `crm.deletion_review` with `phase` (present,
approve, recount), `review_id` and `session_id`, never record names. The card
(`agent-reviews/views/crm-deletion-review.tsx`, CRM pieces through
`features/crm/crm-deletion-review.tsx`) lists the named records, shows
`DeletionSummary`, saves the **Block mail from** choice as a draft edit, and
after a deletion it approved leaves the deleted records' splits and refreshes
(`refreshAfterDeletion`) as Delete does. Its record chips are live previews
until the item is completed; then they take the names the deletion's Trash
entry lists (`deletedNames`, `trashRecordNames`), showing the loading chip
while it reads, and fall back to the live preview where the Trash has no name
(after a restore or purge, or a person deleted with their own company).

The deleted-item poller purges an expired removal in its own transaction
(`crm_outbound::crm_trash`, feature `trash_purge`). For each copy CRM has no
record of under its id, it deletes the pipeline rows whose primary cell names
only purged records, trashed pipelines' included, through the databases write
path as the removal's author, with merge's lock order (pipelines `FOR SHARE`,
then tables). Then it deletes the record's own property values, every favorite
and notification of it, and the removal itself. Other items' references to the
record stay and read as unavailable. A removal that fails waits for the next run
without holding up the rest. A run starts no removal within 30 s of the Lambda's
deadline and rolls back one still running then, so the poller's other purges
finish.

### Exclude one thread from CRM

These controls require `enable-crm-thread-exclusions`, on for everyone in
PostHog since 2026-12-03. The API refuses set/clear while the flag is
unavailable or disabled.

Open a thread from one of your own contributed personal mailboxes (primary or
opted-in secondary; promoted shared inboxes do not carry personal thread
exclusions) and choose **Exclude thread from CRM**
beside sharing in its menu (the title menu on desktop, the thread menu on phone).
An excluded thread offers **Remove from excluded threads** there, even after
mailbox sharing is turned off. The menu disables exclusion with a reason for another member’s thread, an unshared
mailbox, or unavailable privacy state. The phone header keeps its existing
title and Info controls. This stops
sharing your copies through CRM, in every mailbox you share (matched by the
conversation's first message), including mail already contributed, on the next
CRM read. It does not remove the email from your mailbox. Another consenting
teammate's copy of the same conversation may still appear, including the same
messages. Separately granted thread access is also unaffected.
Sales Email uses your own mailbox, so your copy remains visible there too.

Open **Email settings → Excluded threads** to see your exclusions. Each thread
is an email mention with the same icon, subject, and hover preview as mentions
in documents and channels. Click or press Enter to open it, reusing a split that
already shows it. Desktop clicks and Shift-clicks prefer a new split when it is
not already open; phones navigate in place. On phones the Settings
sheet closes to reveal the thread. **Remove** makes that thread eligible again
when your consent and other privacy settings permit; restoration also queues a backfill. Use **Next
page** for further exceptions and **Back to first page** to return. Other members
cannot see or change your exclusion list. **Remove** never opens the thread;
the empty list says **No excluded threads.** Company and contact records and their
existing interaction dates remain; later population recomputes dates from
eligible history. Labels and folders are not supported yet.

Members denied CRM viewing can still manage their own mailbox consent and
exclude or restore their own threads from the email thread menu and the excluded-thread
list in CRM settings. The list uses owner-scoped email references, so a member can
open and remove an exclusion without fetching CRM record, company, or contact data.
Viewing access does not authorize changes to another member's contribution.

## Member access

Existing and new members start with CRM access. An admin or owner can patch a
team with `member_crm_access: { user_id, enabled }`; ordinary members cannot
change this setting, and admins and owners cannot be denied. Mailbox contribution
consent stays unchanged. A denied member keeps the Customers entry (desktop navigation,
Go To hotkeys, the mobile dock and its More sheet) only while `GET /crm/pipelines` lists
a pipeline granted to them directly or through a DM or channel; without one there is
no entry (`useCustomersEntry`, `features/crm/customers-entry.ts`). The list is read
only while access is denied, and again on focus and reconnect: sharing or unsharing a
pipeline sends the recipient no event, so the entry follows at their next focus,
reconnect, or access read that reports a denial. Customers' default tab, with no record, item or settings
open, then replaces its history entry with the pipeline the member opened last
(remembered per person in this browser), else the first listed, and shows the
loading skeleton instead of the access-denied screen while the list or the signed-in
person loads. When access is revoked with Customers open, the list loaded while it was
allowed still names team pipelines, so it is read again first: nothing lands or is
remembered until a list read after the revoke arrives (a refresh settling is not enough,
since a failed read keeps the old list), and a remembered
pipeline that a read list lacks is forgotten. A URL that
names People, a list, an activity feed or a record keeps the access-denied state,
and on desktop a record's denied state (opened from a shared pipeline, say) has
**Back to view**, focused as it opens in the active split, which Escape also
presses: it returns to the list the record was opened from. A default saved view
waits for the access read and does not apply while access is denied. A linked
pipeline the
cached list lacks is read again once before it reads as unavailable. Company/contact
search, Quick Access, user-card actions, and the Customer / Contact picker hide CRM
results once the access read reports the denial, without dropping what is cached.
Preference mutations return 503 while the deployment
rollout is disabled; existing access checks continue to enforce stored denials.
In team settings, admins and owners find **CRM access** in each person's ⋯
(a menu on desktop, a sheet on touch), after the seat plan and role and before
**Remove from team**, only while `enable-crm-member-access-changes` is enabled.
It changes in place; for owners and admins it shows on and fixed, with the
reason, and one note under the list says they always have CRM access. A member
whose access is off reads **No CRM access** on their row's summary line.
A failed save keeps the previous state and can be retried; members do not see these controls.
CRM settings (Settings > CRM, and the CRM sidebar's settings entry) opens with
**Who can use CRM**, the same switch for every person Members shows as a person
row, in the same order, each named `CRM access for <name>`. Owners and admins show
it on and disabled, with **Owner · Always has CRM access** or **Admin · Always has
CRM access** on their row. Both places write the same team setting, so a change in
one shows in the other; members, and everyone while the flag is off, see no section.
An independently shared item can remain open after revocation, but its CRM record
breadcrumbs and task-creation preset disappear. Previews, including email mentions,
show CRM records as no access while access is denied. A CRM deep
link shows a loading skeleton while its first access read is pending, then the
existing retry state if it fails; **Try again** reads again. Only a denial shows
the access-denied screen or closes CRM dialogs; a failed later read keeps the
last answer. **Settings → CRM** keeps the default stages and Email sync while the
read is pending or has failed, with **Try again** after a failure; only a denial
removes them. `GET /crm/member-access` reports current access (and, when
allowed, the member's monotonic `visibility_revision`: the team's less the
advances the member made themselves; `null` when denied or teamless) even when
record routes return access denied. The app reads it as one ordinary query per
signed-in account: at sign-in, on **Try again** and a new login, and on opening
CRM or a record or reconnecting once the last answer is half a minute old.
A start for the account last allowed in this browser opens CRM at once and
stays open while reads fail, as the mirrored policy did; a denial closes it, and
signing out forgets the account. Nothing else waits for it. Losing access or changing team clears nothing on the
device, as when a document is unshared: CRM data already cached stays until it
is read again, when the server refuses it, and opening a record shows no
access. A refresh reads the server again; nothing reloads. Desktop apps on an
older web bundle still clear their cache on a denial until they update. An
advance in an allowed member's `visibility_revision` (such as a teammate moving
a Team person under their private company or making a Team record private)
clears nothing: the server sends each member who lost a record a Soup deletion,
which drops it from the device and its open lists, as for an unshared document;
native binaries built before this still clear on it until they update. Every
read and subscription frame retains its original session generation and is
discarded if the account changes while it is in flight. Company/contact create
forms close after a successful write even if a later access read fails;
revocation closes the record view without reporting the completed creation as
failed or offering a duplicate retry. When verifying revocation, check that
opening a cached record shows no access and that CRM entry points hide once the
access read answers with the denial (after **Try again** or a refresh); cached
list rows staying until they are read again is expected.

After denial, company/contact routes and contact pages, CRM lists, search, CRM
activity, references, and CRM-derived email thread grants require current access
on each request. Batched record previews omit denied records too.
Whole-team pipeline grants no longer apply. Individually or channel-shared
pipelines retain their own values, and each row's company or person keeps its
name on desktop and phone (agents and the SDK also get its domain or email):
`POST /crm/pipelines/{id}/previews` names, for anyone who can view the
pipeline, only the records its rows reference, of a team the viewer belongs
to, and never an archived company or hidden contact for a member. Clicking
one opens the record's access-denied state; opening records still requires
CRM access. They edit a tracked pipeline's existing rows but start none,
since a new row names a record they can't reach: no blank table row, Board
lane **+** or **New**, Timeline create, **Duplicate** (the database
editor's `addRows` capability) or **Import CSV**; a generic pipeline still
takes new rows. This naming exception applies to Team records. The staged private
record checks require current CRM access and check contact and parent-company
ownership separately: a private company or standalone private person requires
that record's owner, a Team person under a private company (which may have no
contact owner) is named for the private company's owner, and a private person
under a private company requires ownership of both; admins and team owners
cannot bypass them. Private record authoring remains unavailable during this
staged rollout.
Add deal, Add contact, the board's add-to-column action and the
CRM import under **Settings > Integrations** are hidden only on a proven
denial, and the server refuses those writes. Text previously copied into a
pipeline cell remains visible as pipeline content.
The denied records screen keeps navigation to these pipelines available on
desktop and phone, including when access is revoked while a record is open.
An open pipeline record's denied state retains the desktop navigation control,
so a collapsed sidebar can be reopened to return to the shared pipeline.
Independently shared pipeline items retain their normal detail headers.
A saved list route stays selected through denial and regrant.

Delivered CRM discussion notifications retain their text, and a queued one can
still arrive under the existing notification policy. Opening the record requires
current access. Exercise denial and regrant through direct API and agent requests
as well as the UI. At desktop and phone widths, open records and an individually
shared pipeline before denial, read access again in each view (**Try again**, or
reopen a record half a minute later), then verify record access is denied while the
pipeline's own values and its rows' record names remain visible. Check
Quick Access, email, references, and structured agent activity for stale results.
Regrant and verify fresh results return. Offline authored drafts, queued writes
and open documents must survive this transition; their cached rows come back
by refetch. A denial clears nothing on the device on any platform once the web bundle has
this change; only a desktop app still on an older bundle clears on a denial.

### Already-loaded activity on denial

With a Team Activity feed already loaded, turn off the test member's CRM
access. Rows already loaded, including names embedded in merge actions, stay
until the feed is read again, as for an unshared document; after a refresh the
server supplies only rows the member can still view.

Separately, with access enabled, open My Activity and perform a CRM merge as
the test member. Confirm its pushed row and embedded record name appear before
a refetch. Turn off CRM access and refresh the page; the pushed row and its
name must be absent from the fresh response.

### Phone rollout

`enable-crm-phone-numbers` is on for everyone in dev and production since
2026-12-11, and local stacks have it on (`default: true` in
`feature-flags.json`). The app hides phone controls while off; web and agent
CSV imports keep phone columns as ordinary pipeline fields. The customer help
page (`apps/docs/product/crm.mdx`)
describes phone numbers: its **Add phone** and CSV phone column passages and
the phone number in its live-update example. Turning the flag off for customers
takes those out of the page again.
Backend replace, append, and CSV phone writes evaluate the same key using the
stable service context `crm-phone-numbers`, failing closed on a missing flag.
A failed read is tried once more. If that fails too, the write is refused with
503 (`contact_phones_availability_unknown` on the phone route), and the app says
to try again. An agent or SDK CSV import with phone columns is refused the same
way before it creates anything; the web import, which creates records first,
stops at its first phone save. Off answers 403 `contact_phones_unavailable`; the
app shows the same try-again message, never the lost-record one. Configure that
context along with the intended frontend audience.
This gate is independent of CRM access checks.

It was enabled once every running server, including agent CSV hosts and all
merge/teardown consumers, understood phone storage. Release v2026.12.10.2 is
the rollback floor: disabling the flag stops new writes but does not make
older binaries safe for stored numbers. A write admitted before disabling may
finish. No database compatibility trigger is used.
