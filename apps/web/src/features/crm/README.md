# CRM ownership

CRM company and contact screens, settings, filters, saved views, lists, import,
export, and company actions belong here. The dependency rules are enforced by
`architecture.test.ts` and the feature rules in `rules/ast-grep`.

Read `crmAccessAllowed` for navigation and create entry points: a pending or
failed access read keeps them visible, while a denial hides them. Fields that
link a task to CRM records read `useCanUseCrm` (`can-use-crm.ts`) instead: a
signed-in member of a team with CRM whose access the server confirmed, so they
appear once the first read answers, never for a pending or failed one, and stay
through a later read until it answers with a denial
(`crmAccessAuthority.provenAllowed`). A denial retires nothing cached. Pass
`crmAccessAuthority.allowed` through `CrmContext.canAccess` for record data and
CRM-owned views; the workspace retains its loading, retry, and denied states, and
keeps its sidebar tools (import, export, new list) disabled until access is allowed.
`allowed` is also true from the start for the account this browser last saw allowed,
and stays while reads fail, as the mirrored policy did; only `provenAllowed` waits
for a read. Opening CRM or a record, and the no-access view (`CrmAccessFallback`)
as it opens and on Back, call `CrmContext.recheckAccess`; returning to the window
rechecks too, and the view's Try again reads at once. A record read refused with
401 or 403 reads at once as well and fails only after that answer
(`CrmRecordDependencies.onReadRefused`), and a read that allows the member again
after a denial invalidates the TanStack queries under `crmKeys`
(`queries/access-return.ts`).
Settings is the exception: its Stages, Deals and Email sync sections read `accessState`
and stay until access is denied, with a retry row after a failed check.
Keep individually shared pipeline navigation available after CRM denial: the
app's Customers entry (`useCustomersEntry` over `primitives/customers-entry.ts`)
stays while the member's pipeline list is not empty, and the workspace's default tab opens the pipeline they
opened last, else the first (`primitives/shared-pipelines.ts`). A
row's company or contact whose own preview is refused is named through the
pipeline (`pipeline-record-mention.tsx` over
`queries/pipeline-record-previews.ts`, one batched request per pipeline, keyed
by pipeline so the name never reaches other surfaces), and opening it shows the
record's denied state. Add deal, Add contact and the board's add-to-column
action follow `crmAccessAllowed`, as does the CRM import under Integrations.
The sidebar's Pipelines section (`components/pipeline-sidebar.tsx`) drops New
pipeline on denial, and the section itself when it has no pipelines to list, no
load under way and no failed load to retry.
The workspace owns the record
detail gate and unmounts its content on denial; standalone record views retain
their own gate and share `RecordDetailError` (`components/record-error.tsx`)
with `CrmRecordDetail` when a record query or render fails, offering Try again
and back navigation (`createRecordBackAction` falls back to Companies or People
when a cold deep link has no split history). Close global company/contact creation dialogs and the merge dialog on proven
denial, and do not navigate to a late successful creation after access has been lost.
The retired CRM/activity/pipeline rollout flags never replace this access gate.
While sharing is off and no mailbox is linked, the privacy controls offer
**Connect email**, which calls `CrmContext.connectMailbox` (the app's add-inbox
flow). Connecting never changes consent; the member opts in separately. The
privacy source rereads settings and policy when the app's primary email link
changes, so a mailbox linked in place (native OAuth) shows without a reload.
Keep owner-scoped email privacy controls, excluded-thread lists, and email mentions
available after CRM viewing access is revoked. The context always supplies the plain
email mention; privacy settings and the thread menu never require CRM record data.
Run the root CRM browser config for its immediate fixtures. It builds the
database-sql wasm the board fixture runs, and loads the board once before the
tests so a cold dev server doesn't eat into their waits. The archive and privacy
suites have separate configs and fixture servers in their own directories.

```text
crm/
  core/         Domain types, permissions, CSV and view validation
  context/      Explicit source/action contracts and scoped providers
  queries/      CRM query factories, cache updates, transport decoding
  primitives/   Reactive workflows: board, stages, views, import, export
  components/   Props-driven presentation and column definitions
  views/        Screens composed from context, primitives, and components
  tests/        Cross-layer CSV integration coverage
  crm.tsx       Company workspace composition
  crm-company.tsx / crm-contact.tsx / crm-settings.tsx
  crm-create.tsx
  crm-hide-action.tsx  Archive and Restore of one record or a selection
  crm-action-items.tsx / crm-user-action.tsx
  crm-merge.tsx  Merge entry points; crm-merge-dialog.tsx is the dialog the app layout mounts
  crm-search.ts / crm-tool-renderers.tsx
  crm-route.ts  Route params, record and item trails, and legacy pipeline link decoding
  route-views.tsx  Authenticated route and shared-view decoding
  crm-hosted-content.ts  Split content that opens Customers on a list, pipeline, or record
  *-adapter.*   Production sources, navigation, persistence, download, collection wiring
```

App code imports explicit entry points at this directory's root. It must not
import `views`, `primitives`, `queries`, `components`, `core`, or `context`
directly. Avoid adding a catch-all barrel that obscures these entry points.

The root adapters construct production dependencies. `context` defines the
capabilities; it does not import their implementations. Views consume these
capabilities, primitives receive narrow inputs, and components render props.
Core modules remain independent of Solid, service clients, and app state.
`features/notifications/mark-row-seen.ts` integrates with shared list activation so
opening a company or contact clears its row's unread notifications immediately.
It uses the row's attached notifications before falling back to an entity read;
the shared notification source owns optimistic state and failure rollback.
The REST fallback waits for the notification feed before reading its snapshot.
The discussion's message reader remains visibility-gated and reads a separate
global feed, so it cannot guarantee that opening a record clears its row's dot.
UI rollout gates read `useFeatureFlag` directly where used; do not pass rollout
booleans through component props or the CRM source contract.

Shared entity representations, transport clients, property editors, and
collection mechanics remain shared. CRM owns its record queries and cache updates.
Pipeline board positions load through the pipeline-authorized endpoint and are
cached by pipeline and view. Move results update the originating view's cache,
even if the viewer switches boards while saving. The adapter supplies the selected
view ID so switching boards also retires unfinished visual moves and sort prompts.
`pipeline-adapter.tsx` turns on `filterFromColumns`, so pipeline column menus offer
**Filter** (database-shared `ColumnFilterPanel`, through `ColumnFilterContext`); other
database hosts leave it off.
`pipeline-view-state.ts` keeps All records filters, sort and layout in the existing
browser preference storage, scoped by pipeline, alongside the selected view ID.
Named views still save through pipeline operations for every viewer. Grid column
creation and deletion refresh that schema before view settings validate column IDs. The
`tests/functional/pipeline-view-settings.spec.ts` regressions exercise sort
restoration after leaving a pipeline and reloading, using production preference state.
Refresh current pipeline queries after a committed create, rename, trash,
restore, or sharing change even when retirement prevents applying the old
response locally. The viewer's own trashed pipelines are the live list's
`trashed` context (`crmKeys.pipelines(team)._ctx.trashed`), so anything that
reads the live list again reads them too; Settings → CRM's Trash lists them
after the removals, and Restore moves the pipeline from one list to the other
before both are read again.

Selective email settings use generated storage-service schemas through the
storage client. The owner/session/team query scope retires drafts on account
changes; each edit pins its observed policy token. Save validates first and
activates only canonical valid rules. Conflicts show the review card without
duplicating the raw server error, keep the draft, and require an
explicit current-policy comparison before admitting a fresh decision. Preview
work starts only on a member action and polls only while its page is open;
unknown or stale counts never appear as current totals. Saved history supplies
verified actor attribution. Rule labels use existing permission-aware identity
previews and retain saved IDs when names cannot be read. Thread labels use only
the batched GraphQL preview; a missing label never loads full email threads.
The same pages render inside the desktop settings shell and phone sheet,
including policy loading and error states. Exclusion loading never appears as
an empty blocklist; failed refreshes retain cached lists with a retry action.

Mailbox removal follows the feature layers: `core/mailbox-removal.ts` (types
and counts), `queries/mailbox-removal.ts` (REST reads, the GraphQL remove and
restore, refusal mapping), `primitives/mailbox-removal.ts` (the prompt and one
restore at a time) and `views/` (desktop, `views/mobile/` with a sheet for a
mailbox's options, `views/shared/`), entered from
`mailbox-removal-settings.tsx`. A prompt keeps one request key per counted
preview: an unanswered removal retries with it, and stale counts ask again
under a new one. The mutations' tombstones and restored rows update the
normalized cache, so lists are not refetched.

Successful domain block and unblock mutations refresh CRM and Soup email
readers without archiving or restoring records. Failed mutations leave cached
records intact. Privacy settings show the server's mailbox-domain refusal
beside its input and existing-entry warning categories as row descriptions;
company-domain and personal-provider explanations remain distinct.
Company selection snapshots and deduplicates the company's domains, waits for
every domain request, and retains failed domains for retry after the company
disappears from suggestions. Keep successful blocks when another domain fails.
Companies and People sort from their column headers (`views/list-sort-header.tsx`),
the header's `SoupViewContextSort` menu, and, on touch, from the filter drawer's
Sort section (`CRM_COMPANY_SORT_OPTIONS`, `CRM_PEOPLE_SORT_OPTIONS`). The `name`
sort asks Soup for `sort_method=name` in the chosen direction; loaded rows reorder
with the same comparator (`compareSoupNames`, unnamed rows last, ties newest first).
Timestamp reversals still reorder only the loaded rows. Sort preferences and saved
views serialize direction via `soup.sort.serialize()` and still accept legacy
ids-only arrays. The Soup list registers Enter on the whole split and leaves it to
any focused button or link outside its rows, so a column header, the sidebar,
the header's menus and search, Sort, Close settings, Retry,
the opt-in banner and the selection toolbar answer Enter themselves. After a
mouse click a column header focuses the list again (`host.focus()`),
so Enter opens the highlighted row; a sidebar view picked with the mouse does
the same. The sidebar opens Companies,
People and lists with `apply(config, { keepSort: true })`, so applying a saved or
default view is the only navigation that replaces the sort.
The Companies search box (`primitives/company-search.ts`) sets the
`crmCompanySearch` query filter after a short pause, as People sets
`crmContactSearch`; the workspace's `searchText` is that box, so the Soup view's
search service never runs for companies and results keep the list's sort and
paging. Saved views and entries with an older `searchText` restore into the restored
tab's own search (`crmContactSearch` on People, else `crmCompanySearch`).
A server that predates the listing's search refuses the filter (`refusesCompanySearch`);
the box then falls back to the search service until the workspace remounts, so a
web release that goes live before its backend still searches.
CRM supplies row/header/empty state slots, filter context, and its own
collection state to the shared collection renderer. Shared collection code must not acquire CRM hooks or
CRM-specific state again.

A record's top bar holds Ask Macro, then Share with Copy link, each its own
island; Email and Task sit beside the name (`views/record-actions.tsx`), then
Add to pipeline and Archive, and
Recent emails, the newest five threads of the Emails list, sits above the
discussion. `RecordLayout` opens the details panel beside the record in a pane
900px or wider and leaves it closed elsewhere; a pane that narrows below 900px
closes it until it widens again. A visible record's Archive follows Add to
pipeline beside Email and Task; an archived record has none there, only
Restore beside its name. Archived identities group one Archived chip with a flat secondary Restore button;
on phones the group wraps beneath the name. Keep identity actions and metadata at
the compact property scale: 24px visible height, 12px text and 12px icons.
Interactive controls reserve 10px above and below their touch faces for separate
44px targets; transparent extensions receive those taps without enlarging the paint.
Use flat controls here because the glass finish owns its own press pseudo-elements.
Top-toolbar controls retain their separate navigation scale.
The chip owns hover/focus/tap explanation; Restore does not trigger that explanation.
`RecordVisibilityAction` handles confirmation, pending, cancellation and retry.
Only admins/owners can archive or restore. Company archive cascades to all people
and disables email syncing; company restore explicitly confirms restoring every
person, including individually archived people. Restore resumes email sync unless
a company domain or its parent is explicitly team-blocked, and queues earlier
mail using existing personal consent. Company and person email lists refresh in place.
A person under an archived company routes to that company before restoration.
Both information panels take their order from `RECORD_PANEL_ORDER`
(`core/record.ts`): Record details, Properties, the company-only Lists and Email
sharing, then References last, so Properties sit ahead of References as in the
app's other side panels; neither has a duplicate visibility toggle. Record
details rows use the side panel's label/value grid
(`SidePanel.Grid`/`SidePanel.Row`), so their labels and values share the
Properties rows' text size, muted label style and label column; long names and
domains wrap. References rows (`RecordItemList` with `panel`) are the side
panel's own item rows, like a document's References: icon and title in 12px
text, 32px tall, starting at the section's text edge, with no list metadata,
and they open their item like the list rows do; its loading rows take the same
shape. The other rows form a grid on the shared `createListController` and
`useListInteractions` from `@app/components/list`, as the channel Calls tab
does: the grid is one Tab stop that highlights its first row, or the last one
used, through `aria-activedescendant`, and its hotkeys live on the list's own
DOM scope and act only while the grid itself is focused, so the record's tabs
and j/k record stepping keep the split scope otherwise, and a pill, link or
menu button inside a row keeps its own keys. Space opens a row like Enter, and every
activation goes through the same `open` as a click. The References empty and
error states are muted lines at the same edge,
like the Lists section's. Companies and contacts list only the team's custom
properties (a job title); a company's deal stage, owner and revenue live on
its pipeline entries, and legacy company deal fields (system Stage, Owner,
Revenue and any team single-select `Deal Stage`) are omitted from a company's
Properties using the same write-freeze predicate as the server. If a failed
catalog read leaves a company `Deal Stage` with unresolved ownership, it stays
read-only (never editable or removable) until confirmed. Both use the shared
`EntityPropertiesSection` and the same edit rule.

Contact headers and Record details share `ContactEmailField` and
`ContactCompanyField`, drawn like task properties. In the header the email
field is one pill, like a task's Tags or Assignees: the primary address, `+N`
for the others and a caret, with every address in a hover card; a blank contact
shows the empty property. Record details lists one line per address, primary first, each with
an envelope icon, then the side panel's add
pill (Add email); the Email label sits in the same label column, on the first
address's line rather than centred on the list. A row shows only the
actions it can take: Remove (the side panel's trash) unless the address links
the company, then Make primary (a pin) unless it is the primary. Rows reserve no
room for them: on desktop they take room while the row is hovered or focused
(the address then ends in an ellipsis), and on touch they
always show. The header pill, an address or Add email opens the email editor,
an add field above the same rows; adding keeps the field for the next address
while the contact can take one. The single address in `companyDomainEmails`
shows no Remove and nothing in its place.

A person's phone numbers are built-in fields. `ContactPhonesField` renders `tel:` chips in the header and `ContactPhonesList` in Record details, including the mobile details sheet. `PhoneEditor` pairs a searchable country calling-code picker (`PhoneCountryPicker`, a Kobalte combobox on desktop and a stacked `PickerSheet` on touch, with country names from `Intl.DisplayNames` in the interface language and no flag emoji) with national-number as-you-type formatting (`core/phone.ts` over `libphonenumber-js/min`). It defaults to the browser's locale region (falling back to `US`), selects the existing number's country when editing, switches country on pasted or typed `+`/`00` numbers, drops national trunk prefixes, and sends canonical E.164 `+<digits>` strings so the server's rule stays unchanged. The field drops letters and symbols as they are typed or pasted and stops at the selected country's longest number (`validatePhoneNumberLength`): extra digits typed or pasted at the end are dropped, and digits inserted earlier are refused. The empty field shows the country's example mobile number, from `libphonenumber-js/mobile/examples` (about 1.4 KB gzipped, imported by the editor in the CRM view chunk, never a startup chunk). From the first blur (other than to the country picker) or Save on, `phoneNumberProblem` marks the field invalid with a short message under it and Save does nothing until the number is fixed; the message clears as soon as it is. Validity is `isValid()` over the min metadata, which checks each country's number ranges and lengths but not per-type patterns, so a number of the right length outside its country's ranges (such as a North American area code starting with 1) is refused while new numbers in existing ranges are not. The server applies the same rule (`PhoneNumber::is_valid`, over a copy of the same metadata) to new numbers from any writer, and the CSV import preview (`importedPhones`) leaves such numbers out, so a refused append never drops the person. The import loads that rule when it reads a contact CSV, keeping `libphonenumber-js/min` out of the CRM chunks that bundle `pipeline-csv.ts`. An unchanged saved number saves as it is. The form keeps Tab, Home, End and the vertical arrows from the hosting menu, so Tab moves between the picker, field and Save, and the caret keys move within the number. Remove moves focus to Add phone, as in the email list. Read-only phone displays (Record details, header Call chips, and person-card Call actions) format saved E.164 numbers with `formatPhoneForDisplay` over the same `libphonenumber-js/min` library (lazy-loaded on person cards so the metadata stays out of startup chunks), falling back to the server's label for unrecognized codes; `tel:` links keep the canonical E.164 value. The editor retains refused values and stays open during saves. The mutation publishes only the returned phone field to authorized detail/address caches; omitted `phones` on older servers hides the editor. `createCrmUserCardActions` exposes Call actions under the existing CRM-access gate. Merge unions numbers; CSV phone headers populate the person rather than pipeline fields.

A person's LinkedIn profile is their own field, not a property:
`ContactLinkedinField` draws a LinkedIn chip after the company pill in the
header, only when one is set, and a LinkedIn row after Company in Record
details. The row shows the link as `linkedin.com/in/<slug>` with Remove and
Edit (the side panel's remove-then-pin order), or Add LinkedIn without one;
both open one field with Save, which stays open until the server answers and
keeps a refused link with the reason under it. The server stores the link as
`https://www.linkedin.com/in/<slug>` and refuses anything else (400), so the
page shows its answer, not the text typed. `LinkedinEditor` applies the same
rule first (`linkedinProfileUrl` in `core/contact.ts`, a copy of
`contact_linkedin.rs` with the same test cases) from the first blur or Save on,
as `PhoneEditor` does: an invalid link is marked under the field and Save sends
nothing. Spaces and zero-width characters are dropped as typed or pasted,
`maxLength` is the server's 2048, and Tab and `CARET_KEYS` are kept from the
hosting menu. Links open through
`openExternalUrl`, so the desktop and phone apps hand them to the browser. A
server that predates the field omits `linkedinUrl` and the row stays hidden.
The user card's Open LinkedIn (`createCrmUserCardActions`) follows Open
contact, under the same rule: a contact the viewer can open, nothing without
CRM access.

Record details puts the Role and LinkedIn labels on the value's line, as the
Email and Phone labels are, so a refusal's message under the value leaves the
label in place.

A person's role is free text and their own field: `ContactRoleField` draws a
Role row after Company in Record details (and the mobile details sheet) with
the LinkedIn row's Remove and Edit, or Add role. The editor's field stops at
`CONTACT_ROLE_MAX_CHARS` (`maxLength` and a paste that keeps what fits and
says so), trims on save, and marks blank text inline without sending it; the
server repeats both rules (400). The mutation publishes the role to detail and
address caches and writes it into the GraphQL cache's contact record
(`CrmContactRoleCacheWrite`), which the People Role column reads. A server that
predates the field omits `role` and the row stays hidden.

The role, LinkedIn and phone editors type through the field components in
`components/contact-field-inputs.tsx` (`RoleInput`, `LinkedinUrlInput`,
`PhoneNumberInput`), which New contact uses too: it offers a role, one number
(while phone numbers are on) and a profile in the details panel's order, checks
them with `core/new-contact.ts` as the editors check theirs, and sends them on
the create. New company and New contact show **Who can see this:** and the
choice (`CreateVisibilityMenu`) while private records are on. The button names
what it sets, so it has no tooltip: one would reopen above the dialog when focus
returns to the button and take the next click outside. A person's dialog reads
the chosen company's visibility, so a private company's person shows as Just me
with Team disabled and is sent without a visibility. A Team create sends no
`visibility` field, which an older server would refuse.

The company is one split pill, like a task's Project: its name opens the
company as an entity link does. It goes to the split already showing that
company, opens a new split with Shift (without selecting), and otherwise opens
in place, after the contact in the breadcrumb trail. `CrmRoute.open` reuses and
focuses a split already showing any opened record — from Companies, People,
pipelines, or links between records — without carrying the source split's list
tab onto it; modified opens (such as Shift-click) decline inline handling so
split navigation brings up and focuses an open split or opens a new split
beside the list. The caret opens the picker, with Remove company
at its foot. A contact without a company shows the
empty property (Company in the header, No company in Record details), which
offers Add company. The picker switches only for a personal-provider primary
with no address on the company's domain, and Remove company shows whenever no
address is on the company's domain (`companyDomain === false`), behind the
shared confirmation dialog. A company-domain contact shows no caret; the
name's tooltip gives the company's full name and that reason. These fields come only from the REST contact detail; a
response without `emails` or `companyDomain` stays read-only, apart from a blank
contact adding its first address.
Header faces stay at 24px with 12px type/icons and reserve separate 44px touch
targets with transparent expansion and margins, except the company's split
pill: a button group clips its segments, so on touch it takes the group's 36px
height, as a task's Project pill does. Record details rows take the side
panel's 36px touch rows. Desktop uses the property popover and entity picker; touch uses the
shared dialog and picker sheet. Drafts remain visible on rejection, pending
saves cannot be repeated, and record identity keys retire drafts when the record
changes, and an editor stays open while its change saves so the outcome shows.
After a desktop change, focus returns to the control that started it:
the pill, the address, or Add email once its address is gone; in Record details
Make primary leaves focus on the address and Remove moves it to Add email as
soon as the address leaves the list, while the save still refreshes the
record's lists, unless focus has moved elsewhere by then; until the save ends,
Add email shows as busy and opens nothing.
While either saves, and after a refusal, focus stays on the button, as on the
phone, role and LinkedIn rows' Remove and on the editors' Save, Add and company
Retry: they take `aria-disabled` and `data-disabled` while saving, never
`disabled`, which would drop focus to the page. For the same reason the
company picker is dimmed but not `inert` while a chosen company saves: focus
stays in its search and a second choice is ignored. After a refusal, choosing
the same company again saves it again, as Retry does; the picker reports that
choice as an empty selection, which otherwise changes nothing. On touch, Done
saves the chosen company again.
Property popovers are menus, which send Tab to their last control; the email
editor stops that so Tab reaches each action. Only committed responses update contact details (the address list
and company eligibility included), both company lists, address lookups and
normalized contact fields, with session and stale-response fences. A lookup
keeps naming the contact only while the contact holds the looked-up address.
The Emails tab sends the record association (`crmAssociation`) alongside every
address or domain as the CRM scope (`crmScope.addresses` / `crmScope.domains`),
so viewer-readable threads linked via the Companies or Contacts property merge
with team-contributed participant mail (and still list when a record has no
domains or addresses); Files adds one
email-attachment participant leaf per address; the server rejects the whole
Emails request when an address is no longer the contact's, so both read the
committed list.

A company's domains are drawn like a contact's addresses, by the same
CRM-internal value components: `RecordValuePill` and `RecordValueList` (beside
`ValueEditor` in `contact-email-property.tsx`), `RecordValueEditor` and
`RecordValueRow`, with `createValueChange` (`value-change.ts`) for the pending
change. `CompanyDomainField` takes a `surface`: the header shows one pill (the
first domain, which is the primary, `+N` and a caret, every domain on hover),
and Record details' Website lists one line per domain with Remove, Open website
and Copy link, then Add domain, its label on the first line. Every domain offers Remove; the server
refuses the one the company is named after, and the refusal shows beside the
rows. The editor adds above the same rows and stays open for the next domain;
the add help sits under its field and the remove help is Remove's tooltip.
Like `PhoneEditor`, `RecordValueEditor` keeps Tab, Home, End and the vertical
arrows (`CARET_KEYS`) typed in its field from the hosting menu, so they move the
caret in an address or domain.
Only the committed response updates the cached company's domain list; the
company's contact details and Team list refresh with it, since which contacts
sit on the company's domains changes, and so does Soup. A refused add keeps its
draft and names the company that already has the domain when the server does.

People, Companies and company Team use an exclusive Visible/Archived filter.
`people-visibility` keeps the workspace choice local to the account/team/role/view,
preserves search and other display choices, and sanitizes shared/persisted contact
filters. Archived People is current-administered-team scoped, server filtered
before pagination; visible People remains viewer-wide. Team reads its contacts a
page at a time from `GET /crm/companies/{id}/contacts/page` (`queries/company-contacts.ts`):
the server applies the Visible/Archived choice (a contact is archived when it or
its company is) and the search, in the order the full list had, and the list loads
the next page as its end scrolls into view. A cursor continues only the company,
Visible/Archived choice and search it came from (anything else answers 400), and the
loaded pages list each contact once. The server's search answer is shown as it
came; only rows of an earlier search, kept while the new one loads, are narrowed
on the client. The company read itself passes `includeContacts=false`. Confirmed visibility and contact edits patch cached Team
pages in place and refresh the lists a contact can move between; a company's
archive or restore also reads again its open tab the change fills (Archived, or
Visible), whose pages never held the people it brings.

Another device's edit arrives as a Soup patch, which updates list rows through the
normalized cache. Open records, address lookups and Team lists are REST reads the
cache doesn't hold: `queries/remote-edits.ts` reads one again when the patch
differs from it (a person's `updatedAt`, a company's name, logo, domains, email
sync or archive state), so the editing device's own echo reads nothing but lookups
that found no one. An archive
or a change to Private sends viewers who lose the record a Soup deletion: the
normalized cache drops its rows, a person leaves the Team lists holding them in
place, and `remote-edits.ts` reads the open record again, which fails and shows
it unavailable. A restore patch reads a refused record again.
A visible person's patch, or one for a company the viewer didn't hold as visible,
reads again every address lookup that found no one: a lookup matches any of the
person's addresses, while a patch names only the primary one (a company's none).
A company's archive or restore, like a change of its visibility, patches every
person it sets (a private one for their owner alone), so open People lists drop
or show them in place; open people of
it and its Team list read again when their archive state differs or their read
failed.
The first CRM view (`createAppCrmContext`) or person card's address lookup
(`useCrmContactByEmailQuery` in `record-adapter.ts`) starts it through
`keepCrmReadsCurrent`, one reader per query client for the client's life, so a
card keeps its lookup current with no CRM view open, and a record the viewer
lost is dropped from the cache if no view shows it when the removal arrives,
so opening it again reads the server before showing anything; a view that
shows it reads it again and says it is unavailable. A change made before any of
them opened, or while the client was offline, reaches no reader, so a card
reads its lookup again each time it opens, as a record view does
(`refreshRecordWhenShown`). A Team list whose read
failed shows loading, not its failure, while it is read again, never lends
its rows to a new search as placeholder rows, and keeps its failure when an
edit patches its rows (`patchCompanyContacts` writes them with
`query.setState`, since `setQueryData` would mark the read as succeeded).

Successful REST mutations write confirmed flags through the normalized Soup update
path and patch paginated suggestions, company search pages and embedded detail
snapshots. Confirmed detail snapshots become stale without an immediate
refetch; active initial reads that were cancelled are restarted.
Pre-write REST reads are cancelled; the normalized exchange fences older responses
containing or declaring the affected CRM types before publication, hydration or
persistence. Flat and grouped Soup pages retain their initial filter dependencies
on continuations, so old empty pages cannot briefly hide a restored record.
Imperative and durable revalidations recover these dependencies at dispatch, before
urql can share them with a later mounted reader. Unknown opaque continuation scopes
conservatively fence both CRM types; known initial scopes retain explicit exclusions.
Refreshes target CRM-capable readers, leaving unrelated lists alone. A refresh
failure is logged separately and never misreports a committed save as rejected.
Session identity is captured before dispatch so a late response cannot populate a
replacement session. Ordinary Cmd-K continues to exclude archived companies and
people through its existing feeds and normalized projections; it has no recovery UI.

Exchange tests cover the normalized-cache race boundary.
Both hidden mutations emit `crm.visibility_change` through request and cache
refresh completion, with the opaque record ID, record type, requested hidden
state, and outcome. `crm.visibility_change.refresh` times cache invalidation and
the dependent query refreshes before the mutation stops being pending.
`crm.people_visibility` measures the display choice through the next paint;
Soup retains its existing query/loading instrumentation.

`task-composer.ts` owns the CRM task preset: the records a new task starts
associated with. The Customer / Contact pill belongs to the shared task composer,
not this preset. CRM registers live `{ task: TaskComposerContext }` values with the provider in
`command/context/create-context.tsx`, scoped to its pane. The app shell owns the
provider and supplies the layout's focus accessor; no global registry or manager
key is involved. The workspace registers the unassociated preset; nested record
getters override it and include already-loaded associations. Teardown restores
the parent getter. Omitted action entries inherit; `task: null` explicitly
suppresses a parent preset when CRM's rollout is disabled.
The selected-record fallback survives detail query errors until the record closes.
Global task creation snapshots the focused pane's getter before opening, without
fetching details or capturing navigation history. Record contexts isolate drafts.

The workspace activity tabs are labelled Sales Tasks, Sales Email, Sales Notes and
Sales Calls. CRM supplies its composer context, and the task composer and Universal
Input's task mode show the Customer / Contact pill to people who can use CRM
(`useCanUseCrm`). The same people get empty Companies and Contacts rows in every
task's, project's and email thread's Properties panel, desktop and phone
(`block-md/component/sidepanel/markdown-panel-rows.ts`,
`block-email/component/sidepanel/EmailSidePanelSections.tsx`), so linking an
existing task, project or email thread to a record needs no Add property, which
then doesn't offer them. Everyone else sees neither row nor a pinned title pill
for them, set or not, and no Add property offer, on a task, a project, an email
thread or a document (Markdown or a file): `useCrmRecordRows` and
`useCrmRecordPanelRows` (`crm-record-properties.ts`) give the panels both the
empty rows and the definitions to leave out, and `useCrmRecordHiddenRows` gives
panels without rows of their own (files) the same props to spread. The values
stay stored.
The standard record task action still associates the task with its record.
The registry and launcher never read this flag. With no supplied context, the
standard composer opens immediately. Each opening snapshots its
context; later flag, focus or record changes leave the open draft unchanged.
The Soup and email SQL optimizations are independent of this frontend gate.

The workspace activity feeds are CRM-linked, not unfiltered app shortcuts.
`queries/activity.ts` sends a constant-size `crmAssociation: { activity: true }`
association selector. CRM resolves every visible company and contact on the server before
Soup filters and paginates the result; the browser does not prefetch the full
CRM or enumerate record IDs in filter trees. The scope excludes hidden records,
including for administrators, and keeps distinct contact IDs even when their
email addresses match. Tasks, Notes and Calls match Companies/Contacts property
links; Notes excludes task, snippet and skill Markdown subtypes. Email matches
visible company domains/contact addresses in the viewer's own mailbox, without
team-scope widening or requiring a property link on the email.

Company pipelines receive a nullable, read-only **Last Interaction** field. The
backend adds it atomically once on first read for older pipelines and supplies
viewer-authorized `crm_companies.last_interaction` values before the shared storage
query engine filters, sorts and pages. A persistent column identity survives rename
and deletion; deleted fields are not recreated. The timestamp follows the Companies
list, including its creation-time seed for manually created companies. Contact and
generic schemas and default sorting remain unchanged.

Customers has no Databases view or record section. A database that holds work
outside companies and contacts is a generic pipeline: `recordType` is null, the
primary column starts as an optional Name text column anyone can retype or delete
(the first column then titles rows), and rows are added directly in
the shared editor with no record picker or stage requirements. CSV import needs
a record to resolve, so it is hidden for generic pipelines; export includes Name.
Retired routes keep old links working: middleware sends a record's `databases`
section to the record, and a database opened under Customers to `/database/<id>`.
A record link written before contacts had CRM ids names a person by email and a
company by its `@domain`. After the legacy redirects, the app middleware looks
it up with the contact chip's lookup (`findAddressedCrmRecord` in
`record-adapter.ts`, injected by `app-router-view.tsx`, bounded by a timeout and
abandoned with the navigation) and redirects to the record's id. When nothing
matches, the chip's toast explains; a click opens nothing, and any other arrival
(a first load, Back) shows the page at the address.
A saved `databases` workspace tab opens Companies.

CRM collection and record lists use full-height empty states, horizontally
centered and raised toward the toolbar, with
creation guidance, distinct search-empty actions, retryable error states, and
shared list skeletons with compact single-line rows, small icons, varied title
widths, and supporting metadata columns that hide in narrow panes. Keep search
and available header actions visible in every state. A failed continuation retains
rows and retries that page.
Workspace activity uses the shared single-row desktop header with New and an
expandable Search control; record-detail tabs retain their section toolbar.
Company and contact headers keep desktop section tabs; touch uses a labeled
header island that opens the shared bottom drawer with the current section
checked under **Switch view**. The standalone company and contact blocks keep
that choice in their history entry (`useEntryState`, keyed by record so a
preview host's other records start on Overview), so Back from an item opened
in a section returns to it. On touch, a Customers record URL with a section
redirects to the record's own page with `sN.crm-section.section`; the page
(`createRecordSection`) opens on it once and replaces it out of the URL. They
save it as it changes: opening a file swaps
the block without leaving its entry, so no leave guard captures it. A collapsed host keeps the section icon and
accessible label; embedded phone headers put the switcher below the breadcrumb
and action row. Keep the
workspace's mobile view strip separate. Restore that strip when access loss
denies an open CRM record, including one opened from a shared pipeline; keep
independently accessible pipeline items' detail headers unchanged. Copy-link islands
are square on touch, with a 24px glyph and the standard 40px icon control.
On touch, record list search has space below the header and fills the row beside
any filter button. Email filters use the shared filter drawer. Each workspace
tab, pipeline, and record section replaces the default app-wide floating action
above the navigation dock through `FloatRegion` (`+ Company` on Companies,
lists, and company pipelines; `+ Contact` on People and contact pipelines;
`+ Entry` on editable generic pipelines; `+ Task`, `+ Email`, `+ Note`, and
`+ Call` on Sales activity tabs; empty suppression on read-only generic
pipelines, loading/unavailable pipelines, and Settings; no override for members
without CRM access), without duplicating those creation actions in touch
headers. Workspace list and sub-view pills sit below record sections (`-0.75` /
`-0.65` vs `-0.5`) so an open record section wins on wide touch. Keyboard focus,
higher-priority composers, and inactive panes suppress it. Preserve record
context, disabled states, and feature gates. Keep the disabled New email action
mounted when company email sync is off so the unrelated app-wide action does
not replace it. Desktop creation controls remain in the toolbar.

Activity rows render stored Companies and Contacts reference properties as inline
pills through the shared Soup row. Pills use the shared property preview and open
a record independently of the row; additional values use the shared overflow menu.
Email still matches visible company domains and contact addresses for feed
membership, but the row displays only stored properties, not inferred matches.
No separate CRM association metadata lookup or row footer runs during paging.
Linked Tasks, Email, Notes and Calls open through nested Customers
routes from workspace activity and record sections. Tasks, Emails and Calls
record sections append only `<item-id>` because their section determines
the renderer; Tasks also omit the redundant `md/task` suffix. These sections reject
redundant typed item URLs rather than retaining fallback routes. Workspace activity
retains `<item-type>/<item-id>` and document metadata. Any other item opened
from a record (Overview notes and Recent emails, Files, or a reference in the
details on a tab that doesn't list its type, such as a task on Team or Emails)
keeps `<item-type>/<item-id>`, with document metadata for documents, after the
tab it was opened from, so closing it returns to that tab
(`crmSectionListsItem` decides which route). The route stores
the item name and record trail in entry state. Route params retain the record and
section; pane search retains the workspace tab. `route-adapter.ts` owns item
navigation and close/history restoration. Keep workspace/pipeline item variants
in its shared route-family table and identify history entries through merged route
params instead of enumerating item route IDs.
`views/item-detail.tsx` renders authorized details in the existing CRM shell
with source, record trail and item breadcrumbs, omitting section labels such as
Tasks and Files. The current record breadcrumb returns to the captured section
and entry state. Preview headers append their own live title and menu after the
source trail without an extra separator; do not duplicate the selected title in
the prefix. Modified clicks keep their existing split behavior: a row the
workspace declines opens through `openEntity`, which takes Shift as a new split,
as Tasks rows and contact and company links do. `openItem` activates the
Customers split before it navigates, as `openWithSplit` does before a replace:
when another split already shows the item, the router brings that split up,
and the focus the click moved into Customers must not take it back.
It opens notes, tasks, snippets and skills in `MarkdownDetail` and every other
file (PDF, Word, image, video, canvas, code, CSV) through `EntityDetail`, by
the shared `entityDetailOpensMarkdown`; `entityDetailHostsSplitHeader` is
whether a detail hosts its touch header, not which viewer it uses. Item URLs,
claims and the viewer take a document's type through `fileTypeToBlockName`, so
a file stored without one opens as an unknown file (download), never as a note.
Standalone record previews retain their normal navigation outside the workspace.
Record-detail lists and activity membership remain unchanged.
Sales Tasks reuse the production Tasks filters, sort, grouping, and list/board/Gantt
layouts (subject to the normal feature flags and touch fallback). They use a separate
CRM persistence scope, and every query, including search and grouped continuation,
retains the mandatory CRM association. Record-detail Tasks stay unchanged.
A record's Projects tab (`record-projects-adapter.tsx`, `CrmContext.RecordProjects`)
mounts the production project rows from `CrmRecordProjectsList` in the projects
feature, scoped with Soup's `crmAssociation` (Tasks' association, without custom entity
properties), in
`RecordSection` with search and New project. Customers nests no projects, so a row
opens through the projects feature's `openProject`, which reuses a split already
showing it and takes Shift as a new split. New project opens the project composer
with the record in Companies or Contacts (a contact adds its company), from the
same `crmRecordPropertyValues` the task preset uses.
Sales Email reuses the shared read/done/attachment/calendar/tag facets. Sales Notes expose
creator and tag filters; Sales Calls expose audience and tag filters. These lists have independent
per-entry search, sort direction, and date/none grouping settings. Date headings follow
the selected sort field in viewer-local time. Sales Email defaults to last-update date groups;
Sales Notes and Sales Calls default to no grouping. Local-only filters continue paging through
empty pages; clearing filters never clears the CRM scope.

Activity extends the existing authorized CRM association path rather than
splitting the feed into independent client queries. This preserves one sorted
cursor and a complete scope without raising GraphQL's filter safety limits.
SQL batching remains useful after resolution, but cannot fix oversized ingress
filters. Deploy the backend association variant before the updated frontend.

When changing behavior, test the responsible primitive or pure function. When
moving behavior, retain query keys, persistence keys, mutation ordering, loading
boundaries, routes, and markup. Run CRM tests plus affected shared collection and
user-card tests, TypeScript checking, `just check`, and the real CRM browser flows.

Pipeline stage requirements are CRM policy over the shared database editor.
Remove a required field's rules before deleting its options, since option
deletion clears values even on rows outside the submitted operation batch.
`queries/stage-requirements.ts` adapts the pipeline-authorized rules; the toolbar
opens the shared-control dialog, and Add deal derives its required fields from
stable option/column IDs. Keep drafts on a refused save. The server is authoritative
for table, board, timeline, agent and import writes. Board and timeline creation
use the host composer so stage and date-range defaults reach Add deal. CSV writes split refused batches,
commit valid entries, and show record-specific failures; option labels enter the
local cache only after their batch commits.

A record page's **Add to pipeline** menu (`add-to-pipeline.tsx`, the device
entry; `views/add-to-pipeline.tsx` and `views/mobile/add-to-pipeline.tsx`)
reads nothing until it first opens: `add-to-pipeline-adapter.tsx` then reads
the team's pipelines and the record's rows through the Pipelines card's own
`CrmRecordPipelineEntries` query, cache-first (same document and variables, so
on Overview the normalized cache answers from the card's request), and a
pipeline's table and stage requirements once its stages or add form show; the
menu's requirements read does not poll (a refused add reads them again), and the Add deal form it opens reads no
Quick Access list because its record is fixed. Rows are created with `writeDatabaseRow`
through the pipeline write path the table uses, so the server's stage guard
applies; `core/add-to-pipeline.ts` decides which pipelines a record can join and
whether a stage needs the Add deal form. `ADD_TO_PIPELINE_FLOW` switches between
choosing a stage and always opening the form; `ADDS_AGAIN` says which record
types may join a pipeline twice (companies, as separate deals). An add whose
answer was lost refetches the rows and warns instead of retrying.

A record's Discussion (`views/contact-discussion-section.tsx`,
`company-discussion-section.tsx`) holds a linked message's scroll
(`EntityDiscussion`'s `scrollReady`) until the header has its record and the
Pipelines card has answered, read through
`CrmContext.createPipelineEntriesLoading`: the card's own query, cache-first
like the Add to pipeline menu's, so it sends no request of its own. Cards that
arrive after the messages would otherwise push a message already counted as
in view below the fold.
