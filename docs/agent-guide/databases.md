# Databases

Choose **Create → Database** to create a database and its first table with a Name
column. **C → L** opens a new database with the normal static split-header title;
opening or creating it does not start renaming or move focus into a cell.
Opening **Ctrl-K** refreshes database discovery so a database created by AI or
another client appears without reloading. **All** and **Documents** categories
match its name, including databases with no view history.

Creating from Home immediately shows the table selector with its **+** menu, **Database
actions**, and **AI** in the top bar; no reload is needed to use them.
In a document, `/database` opens a picker over a local placeholder instead of
creating at once (see [Databases in documents](documents.md#databases-in-documents)).
Where no picker is mounted, such as message composers, `/database` immediately
shows **Creating database…** at the insertion point while the creation module
loads. Moving the caret keeps that insertion anchored; removing it before the
module loads cancels creation.
A successful create opens its new editor while database discovery refreshes in
the background; a slow discovery refresh must not delay the new database card.
Databases open at
`/app/database/<uuid>`; from Drive (its list, favorites, or **New → Database**)
they open inline at `/app/drive/database/<uuid>` with Drive's sidebar in place.
`?tableId=<uuid>&viewId=<uuid>` (what the SDK's table and view `webUrl()` hand out)
opens that table and view over the viewer's remembered tab; without `viewId` the
table opens on its remembered view. Adding `&rowId=<uuid>` (what `DatabaseRow.webUrl()`
and the record panel's **Copy link** button produce) shows that row where
it sits in the table, highlighted (opened as a record when the view does not
show it, as a related-record link does); a row that no longer exists leaves the
table open. The route consumes these keys, so a reload does not reopen the row.
Pasting a row URL or mentioning a `DATABASE_ROW` entity in properties, database
cells, or markdown renders the row's first-column title and icon and opens the
row directly; the record panel header also offers **Copy link** and **Share
database** when hosted in a Macro database.
A database contains tables; records belong to a table and
its properties describe each record. The database name in the split header is a
static label until edited. Double-click it or choose **Rename** in Database actions
to edit the same inline title with the current name selected. Enter or leaving the input saves and closes it; Escape cancels. Saving
a title does not enter the grid, and a failed rename shows a toast. Reload to verify
the saved name persists. Viewers cannot enter rename from either entry point and
see the split header's `viewer` badge instead.

On touch devices the split header is the title, the access badge, Share and Info.
Tap the title for its menu, a sheet that starts with the whole name and holds
everything else the desktop header offers: **Ask Macro** (the desktop **AI**
button), **Rename** (a dialog), Copy Link, Copy ID, Favorite, Change icon,
Duplicate, Move to folder, Import CSV, Webhooks, **Download table as CSV** and
Delete. A column's arrow opens a sheet too; **Change type** there shows the
column's current type and opens the list of types in the same sheet, with **Back**.

On touch devices the page's first row holds the **New** button for records and
search, and the second row the view tabs, filter, sort and **View actions** (rename
or delete the selected view, or create one). The selected view's tab is scrolled
into view. On phones the split header has no table tabs: the first row starts with
the table menu (the open table's name), which lists every table, **New table**
(a dialog asks for its name) and the open table's forms; a database with no
tables shows **New table** in the page instead. Rename, reorder and
delete tables on a tablet or desktop.

**Database actions → Duplicate** (any grant, viewers included) copies the database
into a new one named "<name> copy" that you own, and opens it in the same split.
The copy has every table, column (options and colours, formulas, relations within
the database), view (filters, sorts, layouts and hand-placed board cards) and
record, under new ids. A relation into another database stays only if you can see
that database; otherwise the column and its view references are left out.
Sharing, forms, webhooks, saved queries and row history stay with the original.
Drive and list rows offer the same **Duplicate**, and agents use `DuplicateItem`
with `entityType: "database"`. Verify by editing a record in the copy and
checking the original is unchanged.

Reopening a loaded table or view shows its cached rows while a background read
checks for changes. Wait for refreshing to finish before asserting server
reconciliation; visible rows alone do not mean the network read has completed.
Concurrent cache-only misses must not fail an outstanding network row read. A
successful background read clears an earlier refresh warning; a genuine failed
read keeps the warning and its Refresh action.

**AI** in the split header opens an agent chat about the database. Its composer
starts with a mention of the database; the schema and table guidance go to the
agent privately as session instructions, so the sent bubble shows only what you
typed. Plans that include the database model run the chat on it.

Database agents discover with `ListDatabases` and `DescribeDatabase`, then use
`QueryDatabase` for rows and schema commands (`CREATE DATABASE`, `CREATE TABLE`,
`ALTER`, and `DROP TABLE`). `DescribeDatabase` omits saved-view definitions and
conversion lists by default; request `includeEditingMetadata: true` when those
are needed. `SaveDatabaseView` / `DeleteDatabaseView` manage table and kanban
presentation; `SaveDatabaseQuery` saves a live answer. Document live-answer agents
remain read-only, including schema commands and database creation.

Programmatic clients use `POST /databases/query` or the SDK's
`database.query(sql)` / `macro.databases.query(sql, options)`. The service runs
one statement as the authenticated user, across their visible databases; writes
require edit access. Pass returned `readVersions` as `baseVersions` to guard a
follow-up write, check `truncatedTables` before reporting aggregate totals, and
never automatically retry a write statement. `POST /databases/query/read` (SDK
`database.read(sql)` / `macro.databases.read(sql, options)`) runs one `SELECT`
the same way and refuses any write or schema command, so a reads-only credential
can query.

`POST /databases/queries` saves a question; the service compiles it against the
caller's databases, refuses anything but one `SELECT`, and, when the request names
chart columns, refuses columns the `SELECT` does not return. The SDK's
`database.saveQuery({ sql, title, display })` (or `table.saveQuery`, or
`macro.databases.saveQuery` for a question whose tables span databases) returns a
`SavedQuery` whose `toBlock()` is the `<m-db-query>` block to put in a document,
and whose `withView()` restyles the answer without saving a new question.

The browser compiles table dependencies before reading. Direct `macro.people`
SELECTs execute filtering, grouping, DISTINCT, ordering and limits in the existing
local Turso cache, including fresh queries offline after contact synchronization.
Results are bounded to 500 rows, 64 columns and 512 KiB of scalar text; explicit
small SQL limits are not marked truncated. Keyed joins read only the current
bounded identity set; an unbounded people join is an explicit capability error.
People joins on email, name or generated row IDs are unsupported and must report
an error rather than treating those keys as user IDs and displaying an empty answer.
There is no `/databases/read` route and no remote SQL or full-directory fallback.
Cold/incomplete synchronization and unsupported native binaries remain errors,
not empty answers. Ordinary tables keep their existing GraphQL/cache row source.
Account/session, storage generation and input transitions fence publication;
authority changes clear old answers. One physical local read and one replaceable
pending input prevent obsolete queries accumulating. Contact hydration/completion
and committed changes refresh visible results without querying a server.
Contact synchronization completes after bounded exact-membership verification,
not merely after downloading pages. Failed/interrupted verification stays incomplete;
verified removals disappear from local SQL, while delayed older hydration cannot
restore them. A later successful positive lookup/backfill can add them again.
## Feature flag

`showDatabaseSql` (`VITE_SHOW_DATABASE_SQL`) shows the SQL behind database answers.
`enableEntityPropertyColumns` (`VITE_ENABLE_ENTITY_PROPERTY_COLUMNS`, on by default in dev/local) enables adding **Entity property** columns from **Change type**.

The table selector matches the inset project/channel navigation. In narrow panes,
scroll its tabs horizontally with a trackpad, mouse wheel, or the arrow buttons.
The **+** menu stays visible, and focusing or selecting a table reveals its tab.
Tab, Shift+Tab and the number keys switch tables while the keyboard is on the
database pane itself; on a cell, Tab moves to the next cell as before, and
with a range of cells selected neither Tab nor a number key changes the table.

The grid’s sticky bottom summary shows the loaded saved records in the current view.
While more pages remain, it says **records loaded** and calculations cover only
those records. Loading every page makes the summary cover the full view.
Choose **+ Add calculation** in a column’s footer for filled/unique counts, or
sum, average, min, and max on numeric columns. Numeric columns default to Sum.
Calculation choices are local to the open table, not saved with the view.

## CRM pipelines

Clicking a company/contact cell opens its picker while preserving the current
label. Type to search for a replacement; Escape cancels and restores cell focus
without changing the record. The picker opens without an entrance animation.

Pipelines are created from the CRM sidebar's **New pipeline** action. Their
records are read and edited through the pipeline's access; they are not standalone
database app entities and do not appear in the Databases list. Anyone who can edit
a pipeline, including every member of a team pipeline, can **Share** it with people
and channels and change or remove their access. The message carries the pipeline and
grants the chosen level before it is sent. Recipients on the pipeline's team then see it in their
CRM sidebar. Viewers can only copy its link. Only the owner uses **Share → Team access**
to switch between **None** (private) and **Edit** (team). A pipeline's primary
company/contact reference is required. The same company or contact can appear
in multiple independent rows, including through the row menu's **Duplicate** action.
The reference column and table are protected against removal or type changes. See
[Customers (CRM)](crm.md#customers-crm--appcomponentcompanies) for the flow.

Teams migrated from the legacy CRM have a team-shared **Sales** pipeline with
their visible companies and copied Stage, Owner and Revenue values, including
closed and unstaged companies. Hidden companies are excluded. The migration is
a one-time copy. A second copy records remaining visible-company values in an
existing matching entry in any live team-shared company pipeline, or appends to
**Company deals** when none matches; if the append pipeline is busy, the retry
skips that team while committing its page, leaving those companies deferred
until the retry procedure in
[SALES_BACKFILL.md](../../crates/databases/crm/SALES_BACKFILL.md) runs again.
Legacy company deal fields (system Stage, Owner, Revenue and team single-select
Deal Stage) no longer surface on company property reads or company definition
listings, whether or not recorded in `crm_retired_company_deal_definitions` (so
deferred or unmappable legacy values do not appear on Properties either);
non-company entities keep same-name fields, and stored archived values stay
private on the company until restore copies any mappable deal values
transactionally (an archived company whose only legacy value is an unmapped
system Stage—leaving resolved stage, owner, and revenue all null—restores
without creating a pipeline entry, and that Stage value stays hidden from
company property reads). Pipeline rows
and their other cells are not hidden when a Company reference becomes inaccessible.
The pipeline can be renamed, customized or trashed normally.

Pipeline primary columns use the shared database column protections: their header
must disable deletion and type changes. Renaming and reordering remain allowed.
The primary column is non-nullable: inserting a row without its record, clearing
its cell, or choosing an empty list fails without saving any of the batch.
Company pipelines accept one company; contact pipelines accept one contact.
The referenced record can belong to another team if the editor can access it;
pipeline sharing does not grant access to the referenced record's details.

Pipelines use the shared database editor. Verify that column-menu sorting orders
all records, including records beyond the first page, and that opening a record
keeps it available when a view filter excludes it. Cell edits and **Add column**
use pipeline authorization. Viewer grants hide editing controls.
Pipelines poll every five seconds. A poll that returns unchanged data must not
remount company previews or request them again.

### Pipelines from AI chat

Chats and agent sessions manage pipelines with their own tools, not the database
tools: `ListPipelines`, `FindPipelineEntries`, `AddToPipeline`,
`UpdatePipelineEntries`, `RemoveFromPipeline`, `CreatePipeline`, and `EditPipeline`.
They address entries by the company or contact they track, fields by name, and
stages by label, so "move Acme to Negotiation in Sales" or "how many deals are in
Demo?" work without ids. Each tool row shows a kanban icon and expands to the
entries it read or changed; an update lists every field before and after.
To verify, ask a chat to move a company between stages and check that the pipeline
row (within the five-second poll) and the company page's **Pipelines** card both
show the new stage. A pipeline created or
renamed from chat appears in the CRM sidebar as soon as the tool finishes.
In code mode every pipeline tool, `CreatePipeline` included, runs through
`macro.crm.pipelines` in `ExecuteCode`, shown as an ExecuteCode row.

## Properties and records

An embedded records editor can allow cell edits while its host controls the
schema. In that case, column creation and schema actions are absent; record
editing still works. The standalone database app keeps its full column controls.

Use **Add column** immediately after the table’s headers. It creates an **Unnamed**
Text column (**Unnamed 2**, and so on if that name exists), selects its name in the
header, and lets you type immediately while creation saves in the background.
Renaming or editing the new column waits for creation to finish; a refused
creation removes the preview and shows an error. Enter saves the name and immediately
puts the typing cursor in that column's first cell, without waiting for creation
or renaming to finish. Escape keeps the default name.
There is no creation dialog. Double-click a header, press F2 while it is focused,
or choose **Rename column** from its arrow or right-click menu to rename it later.
Its type icon stays in place while editing. A rename updates the cached column
label before the save finishes and keeps the same header mounted; the old name
must not flash back while the schema refreshes. Reload to confirm it persisted.
SQL refers to tables and columns by
their display names (double-quoted), so a rename changes the name a saved query
must use.

The current type has a checkmark in **Change type**; selecting it leaves the column unchanged. Types that cannot convert any existing values are omitted, while empty columns can still choose a new type.

The header arrow menu groups schema and view actions. **Change type** checks the
column's values against Text, Number, Percentage, Select, Multi-select, Date, Time range,
Checkbox, URL, People, Documents, Tasks, Projects, and relations to tables in this database
(**Related table**) or in any other database you can see (**Other databases**, one
submenu per database, by name), showing
"Checking values…" meanwhile, then lists only the types the column can become (a
checkbox can only become text; only an empty column can become People or a
relation). Number and Percentage share the same stored values: 0.25 as a number
is 25% as a percentage, with no rescaling when the type changes. A type some values would not survive shows how many, such
as "3 values aren't numbers · Converts into a new column"; it never changes the
column in place. Choosing it opens a confirmation listing a few of those values,
and **Convert into a new column** adds a column of that type right after this
one, named like "Amount (Number)", filled with the values that convert (one ops
batch), leaving this column as it is. Every other type converts immediately. A
type change never empties a value; only deleting a cell, row, column, table or
option does. Plain number strings can become numbers; padding, leading zeros and
ambiguous values count as values that don't fit. A date becomes its `YYYY-MM-DD`
text, or a one-day range. Text and single selects become ranges when each value
is `start/end` or one date; a range can only become text. Changing a placement never changes another table that uses the same property.
A relation can hold multiple records. A relation into another database reads,
searches and opens that database's records (in a split when the grid is a full
database), and people who can't see that database see its cells as unavailable.

**Formula columns.** **Change type → Formula** opens the formula editor under the
header. On a new, never-filled column the formula column takes its place and name;
on any other column it is added right after it (named "Formula"). Type the formula
(`{Unit price} * Quantity`, `Due + 7`, `Due - Started`) or click the column and
`+ − × ÷ ( )` buttons below the input; only number, date and other formula columns
are offered. The line under the input says whether it gives a number or a date, or
why it does not parse (`The formula ends too soon.`, `A date can't be multiplied
by a number.`); **Save** stays disabled until it does, and Enter saves. Names with
spaces go in braces. Numbers added to a date count days; a date minus a date is
the days between them. An empty number counts as 0 unless every input is empty.
Formula columns show an ƒ icon, their cells are read-only, and their header menu
has **Edit formula**. A number formula also offers **Change type** between Number
and Percentage. Values follow edits to their inputs
at once, and sort and filter like numbers or dates. Deleting a column a formula uses
is refused ("Total's formula uses Quantity; change that formula first").

**Entity property columns.** When `enableEntityPropertyColumns` is on, **Change
type → Entity property** (disabled with *"Add a Documents, Tasks, Projects,
Companies, or Contacts column first"* if the table has no compatible single-entity
column) opens a
two-step picker (popover on desktop; bottom sheet on touch devices): choose a
compatible single-entity source column on the same table (`Documents`, `Tasks`,
`Projects`, `Companies`, or `Contacts`; auto-selected when there is only one),
then search and pick a custom or system property for that entity type and confirm
the column name (prefilled with the property name, or `{Source} · {Property}` if
taken). Personal (user-owned) properties show a note that only you will see their
values. Entity property columns render read-only cells with the live target
property's type and select options, stay synced as the referenced entities change,
and support filtering and sorting. Their header menu shows the link subtitle
(`Spec Doc → Role`) and **Edit property link** (retargeting the source column or
property) while hiding **Change type** and **Edit options**; a deleted or
inaccessible target property shows a header warning and blank cells without
breaking the table. Deleting or retyping the source column while referenced is
refused, and formulas cannot reference entity property columns.

**Delete column** opens a confirmation;
it removes this table’s column and values while preserving other tables.
Drag a column header left or right to reorder it, or use **Move left / Move right**.
Holding or dragging a column menu item, including a type choice, does not move
the column; a drag must start on the header itself.
To add a column next to another, right-click its header and choose **Insert left** or
**Insert right**: a Text column appears on that side with its name selected for
editing, and its type is inferred from what you type.
An orange insertion line shows the exact boundary before or after the target
column. Release to place it there; Escape cancels. Original-position and
offscreen boundaries show no line and do not change the order.
The pointer can pass over the rows while reordering. Hold it at the grid's left
or right edge to scroll to other columns. Drops move immediately while saves are
queued, so another drag does not need to wait for the previous save.

The first nonempty entry in a new default Text column, including a new database's
or table's Name column, sets its type. A plain number becomes Number. Choosing an
item from a standalone `@` search makes the column the corresponding reference
type, such as Contact. Other entries keep Text, including identifiers with leading
zeros. Choosing Text explicitly disables inference. Populated columns never infer
a new type. Single-value reference cells use Macro’s native mention menu, limited
to the selected kind (for example, People shows users and Tasks shows tasks).
Arrow keys navigate, Enter chooses, and Escape returns without changing the value.
Tab and Shift+Tab move on to the next or previous cell, choosing the highlighted
entry once a search is typed or the highlight has moved, and otherwise keeping the
value, as a select cell does.
Delete clears a selected reference cell. A Projects cell (Task Projects, entity
`INITIATIVE`; `PROJECT` is a Drive folder) opens the task Project field picker
directly. Typing on the cell starts the search, and a phone opens the picker as a
sheet. Choosing a project saves at once,
choosing the current one again keeps it, and it cannot create a project. A project
the viewer cannot open reads `Project unavailable`. No database or pipeline gets a
Projects column by itself: someone adds it. Click a populated document/file or
project reference (or press Enter) to open it in another split while keeping the
database open; nothing opens for a project the viewer cannot open. On touch, tapping uses the
app's normal forward navigation. Right-click a populated editable reference to
choose a replacement; F2 also opens the picker, and Escape cancels. Empty
references still open the picker on click. Read-only references can be opened but
not changed.

Multi-value entity columns such as Contacts show a named chip for each stored
reference in the grid and record details. These fields are read-only in both
views. Linked-record relation fields have their own picker for records in the
related table.

Text supports Markdown and inline native mentions, including CRM contacts when
contact search is enabled. Type `@` followed by part of a contact’s name, then
choose the contact to save the surrounding text and the mention together. The
cell uses the same mention encoding as documents.

### Select options

A select or multi-select cell opens an option picker at least as wide as the cell,
with its search field focused (**Search or create…**) as a borderless row above a
divider. Typing filters the options; when the typed name is
not an option yet, a **Create “…”** row adds it, picks it, and keeps focus (on the
cell for a single select, in the search for a multi-select, which stays open). Arrow
keys move through the rows and Enter picks. **Clear value** is a full-width row
below a divider at the bottom, aligned with the options. It empties the cell and
stays available while searching.
From a freshly opened picker, Down starts at the first option and Up starts at the
last. With no search text, Down after the last option focuses **Clear value** when present; Enter clears.
From that button, Up returns to the last option and Down returns to the first.
Multi-select pickers toggle each option and keep the others.

Each option row has a **⋯** button (`Edit <option>`) that opens the option editor:
**Option name** saves on Enter or when you leave it, the colour swatches (the same
picker tags use) recolour it, and **Delete option** asks for confirmation ("Cells
using “X” will be cleared.") before removing it and clearing it from every cell.
When the column's property is used outside this database, the editor says
**Changes everywhere this property is used.** The same editor opens from a column
header's **Edit options** menu item. Board lanes expose name and color editing
directly in the header. Changes show at once and roll back if the server refuses them.

**+ → New table**, at the right edge of the table selector in the split header,
adds an inline name field to the tab strip and focuses it immediately. Enter a
name and press Enter or leave the field to create the table with a Name column.
Escape cancels the draft; leaving an empty name also cancels. Duplicate names
are rejected inline. The table and its column are one request, so a failure
creates neither and keeps the draft available to retry with Enter.
To rename a table, right-click its tab and choose **Rename table**, double-click
the tab, or focus it and press F2. These actions also work on inactive tabs.
The tab itself becomes an input. Enter or leaving the input saves; Escape cancels.
Renaming preserves records and views. A concurrent rename asks you to reopen
the editor, and a failed request keeps your draft available to retry.
To reorder tables, drag a tab along the tab strip; an accent line shows where it
will land, and Escape cancels the drag. From the keyboard, focus a tab, press
Shift+F10 (or right-click it) and choose **Move left** or **Move right**; each is
disabled at its end of the strip. The new order shows at once, is saved for every
viewer, and survives a reload. If the save fails, the tabs return to their previous
order and a toast says so.
To delete a table, right-click its tab and choose **Delete table**, then confirm in
the dialog; its columns, records and views go with it, and a refusal shows as a
toast. A database's only table cannot be deleted: the item is disabled there.

An editable empty row always follows the records. Enter a value in any of its
cells to create a record; the next empty row appears immediately. Merely focusing
or tabbing through an empty row does not save an empty record. A row whose
table has a column that needs a value, such as a pipeline's Company or Contact,
is created once that column has one; values typed first wait in the row,
undimmed, and the empty cell reads Required. Reloading or closing the page asks
first; a row emptied before it is created goes once focus moves to another row.
Click a cell to edit, or focus it with the arrow keys and start typing. A link
in a text or URL cell opens like a link in a document (hover shows its preview,
right-click shows the browser's link menu); clicking anywhere else in the cell,
Enter, or typing edits it. A URL value that names no domain, such as `TBD`,
stays plain text. The
whole cell takes the click, including the space below its value when wrapped
pills make the row taller; values sit vertically centered in such rows. Enter
saves and immediately edits the same column in the next row, including the empty
new-record row. Typing there starts the next record without waiting for the
previous save. Shift+Enter moves up, except in a text cell, where it starts a new
line, as Alt+Enter does. Moving places the typing cursor at the end of
the destination cell's text, ready to type. The active cell has one subtle outline,
with no additional border around its editor. A text cell opens in place at the
weight and line height it shows, and its row grows to fit a long or multi-line
value; closed, the cell shows a multi-line value's lines joined on one line. Arrow
keys inside a text editor move through its lines, wrapped or not, and leave the
cell only from its first or last line. Escape cancels. Tab saves and immediately edits the next writable cell;
Shift+Tab moves backward, and both wrap between rows. Read-only columns are
skipped. If a pending save infers a column's type, the cell currently being typed
in keeps its editor, draft and focus until it is committed or canceled.
Select values open the option picker; checkboxes change
directly. Type on a selected select cell to search its options; Enter chooses a
match, and Tab chooses the highlighted option or typed match before moving on.
Blank cells stay visually blank; no `Unnamed` placeholder is inserted. Delete
and Backspace both clear a selected cell immediately, including select and
checkbox cells. While editing text, they retain their normal text-editing behavior.
Number cells display thousands separators (for example, `100,000`); opening an
editor shows the raw number for editing. Invalid numbers and integers outside the
safe integer range stay in the editor with a failure outline instead of saving a
rounded value. **Enter a valid number** appears in an opaque, focus-only hint. Leaving
the field hides the hint but keeps the draft and outline; other fields remain
editable, including through Tab or Shift+Tab. Correct the value or press Escape to
cancel. Signed decimals and scientific notation remain supported.
Percentage cells store a fraction and display it with a percent sign (`0.25` shows
as `25%`). The editor shows percentage points without the sign, so typing `25`
stores `0.25`. A trailing `%` is accepted. Changing Number to Percentage does not
rescale existing values. Filters and column totals use the displayed percent, not
the stored fraction.

Date cells open Macro's date selector (the one tasks use): type a date or phrase
such as `tomorrow`, `3d`, or `feb 17` and press Enter, or pick **Custom date...**
for a calendar. Typing on a selected date cell starts that search; Delete clears
the date, and Tab leaves the selector without changing it.
Time-range cells show their days (`Oct 9 – 13, 2026`) or, with times,
`Oct 9, 9:00 AM – 5:00 PM` / `Oct 9, 9:00 AM – Oct 13, 5:00 PM`. They open the
calendar event composer's date/time fields (`components/date-time-range`), with
focus on the first, all on one row: a date button per end that drops down a
calendar, and, with times, a time field beside each (type `3`, `3p`, `330` or
`15:30` and the 15-minute list jumps there and fills in the rest; Enter, Tab
or leaving commits, Escape restores; an end's times show the duration from the
start), an **All day** switch, and an × (**Clear**), which empties the range and
closes. An empty cell shows **Start date** / **End date** and starts all day;
the first day picked sets both ends. A new start carries the end along,
keeping the range's length. Turning All day off gives each end the next full
hour, an hour long. An end before the start is shown in red with an inline
message and never saved. Every other change saves at once; the fields' lists
open inside the menu, Escape closes an open list and then the menu, and a
click outside closes it. Delete on the cell empties it
too. Range filters test a whole day: contains (the range overlaps that day),
does not contain, starts after, starts on or before, ends before, ends on or
after, so a 1 PM to 5 PM range contains its day. Properties of type **Time range**
edit with the same fields.
Invalid numbers remain in the editor for correction.
Drag across table cells to select a rectangle, or Shift-click another cell to
extend from the first cell. From the keyboard, Shift+Arrow grows or shrinks the
rectangle from the focused cell, Shift+Cmd/Ctrl+Arrow runs to the edge of the
data, Shift+Home/End to the ends of the row, and Cmd/Ctrl+A selects every loaded
cell; a plain arrow collapses it. The grid marks itself
`data-owns-arrow-keys`, so these keys don't move split focus. Inside an open cell editor Shift+Arrow selects
text as usual. Delete or Backspace clears editable cells in that
rectangle as one undoable change; read-only cells are skipped. Newly saved rows
can be included immediately; unsaved insertion rows are excluded. Escape clears
the selection. Other participants see the selected range with a colored outline and
name banner, including when the selection covers several rows and columns.

Arrow keys also move between checkbox and closed select cells without changing
their values or opening a picker. Enter opens a selected select cell's picker.
Blank grid lines continue below the editable row to fill the available space.
Rapid edits remain attached to the same row while its first save is in flight.
Committed cell edits continue saving to their original table if you switch tables
while that first save is in flight.

Right-click a cell or row number for **Edit cell**, **Open record**, **Rename**,
**Duplicate**, or **Delete record**, as applicable. Shift+F10 or the keyboard menu
key opens the same menu for a focused cell. Right-clicking an active text input
keeps its native copy/paste menu. Duplicate copies editable values into a new row
and focuses its name. Deletion requires confirmation.
A record titled by a company or person goes by that name, as its title cell
shows it, wherever it is named: a row's Open button, the delete confirmation,
the notice for a saved record the filters hide, a board move's announcement, and
a timeline's labels, bars, chips and their menus.

Click a row number or choose **Open record** for a compact centered dialog. The
name is editable once at the top, with the remaining properties below. Tab moves
directly between editable fields; previous/next controls browse the current view.
Close or Escape returns to the grid.

Relation cells show the names of records in their related table. Click one or
start typing to search that table, then select records to link them. The selected
chips open the referenced record in the compact editor; their **Remove** buttons
remove only the relationship, never the related record. Enter selects a match.
Tab selects a searched match before moving to the next cell; with an empty search
it only moves. Escape closes the picker and returns focus to the cell. Choosing a
relation in the empty row creates the record and its links together. View-only
users can open references but cannot select or remove them. Relation cells show
current record names, and unavailable records have a readable label. Search and
sorting skip relations; a relation filter can only test whether it is empty.

Rows are read in the browser: the grid runs its view, and relation pickers, CSV
export and live answers run their SQL, in the database engine over Soup GraphQL
(`/items/soup/graphql`), while every edit (a cell, a new or deleted record, a
card move, an option change, a view change, and every table or column change)
is a batch of typed ops sent to `POST /databases/{id}/ops`, applied together or
not at all. New tables, columns and options carry ids the client mints, so
later ops of the same batch can name them. Agents and MCP write SQL,
which the same engine turns into those ops on the server, and their schema
tools send the same ops.
When databases share a table name, a selected database takes precedence for
unqualified table names. Database-qualified names still select that database;
without a selection, duplicate table names are ambiguous.
Rows keep the table's order unless the view sorts them. After each of your own
edits the grid reads its rows again, and another viewer's edit reaches an open
grid or answer within a moment through the gateway's table-changed message; a
changed filter keeps the current rows on screen until the new ones
arrive.

Edits save automatically, and the last write to a cell wins. A cell whose edit
is queued or saving shows its value dimmed until the save lands. A failed save
appears as an actionable error above the grid; **Retry** reapplies the rejected
change. Retry and dismissing the error return focus to the edited cell, and
Discard draft to the cell that last had focus. When that cell is gone, or goes
with the discarded draft or a retried delete, focus moves to the cell now in
its place. Refresh leaves focus on the notice. A failed refresh after a successful save
offers a refresh action; creating the record again would create a duplicate.
When that notice clears with focus on its Refresh, focus moves to the cell that
last had focus.
If a row's create response is lost, its draft remains and the notice says it may
already be saved. **Refresh** only reads the latest rows. Compare them with the
draft, then use **Discard draft** to remove the local draft without deleting any
saved record. The same uncertain draft cannot submit another insert.
View-only access allows browsing, searching, and filtering or sorting All records
for yourself, but disables data, schema and stored view changes.

## Table, board, and timeline views

Tables contain the records; **Views** are shared ways to show them, stored with the
database and the same for everyone who can open it. **All records** is always first:
the table in its own order. Filters, sorts and column changes made on All records
change only what you see, until you make a view of them. Viewers can search and use
All records; only editors change stored views.

**New view** (the **+** beside the tabs; under **View actions** on touch devices) opens a dropdown with **Table**,
**Board**, and **Timeline**. Choosing one immediately creates and opens it with an
available default name, keeping the current filter and sort. A board starts grouped
by the first single-select or single-person column, or creates a Status column if
there are none. A timeline spans the first date-range column, or creates a Time
range column if there are none. A view tab's right-click menu switches a stored view
with **Show as table**, **Show as board** (one item per grouping column, or
**Create a Status column**), and **Show as timeline** (**Along …** per date-range
column, or **Create a Time range column**). After creation, use the **Group by** dropdown in the board toolbar to change
the grouping column. Card settings stay; lane ordering resets for the new groups.
Multi-selects and checkboxes cannot group a board. Double-click a view tab, press
F2, or right-click it and choose **Rename view** to rename it in place (Enter saves,
Escape cancels). **Delete view** asks for confirmation; the records stay. Drag a tab
to reorder the views.

**Filter**, **Sort**, and **Search** sit at the right of the views row. In **Filter**, the first condition reads **Where** (only there, never inside a
group); the second row has the **And**/**Or** choice for the whole filter. **Add
condition** adds a test; **Add “any of” group** (or **Add “all of” group** when the
filter matches any) adds a nested group joined the other way. A group is a box headed
by its own **All of**/**Any of** choice and a trash button (**Remove group**), with
its conditions under it and its own **Add condition**. Every label, field, typed value
and button in the panel is the same 14 px size; the property and test selects show
the full name in a tooltip when it is cut off. On a phone, **Where** and **And**/**Or**
sit on their own line above the condition, whose property, test and value fields stack
at one width, and a group's **All of**/**Any of** lines up with its fields. Tests fit
the column: text (contains, is, starts
with…), numbers, dates (before, after, on or before, on or after), checkboxes (checked
or not), select options (**is any of**/**is none of**, or **has any of**/**has all
of**/**has none of** for a multi-select), and emptiness for any column. Options are
picked from the app's filter menu: each row has a checkbox, the option's colour dot
and its name, and hovering a row shows **Only**, which keeps that option alone (Enter
or Space toggles the focused row); the field shows the chosen options' dots, then
their names. A condition still being filled in is
ignored and not saved. **Sort** orders by one or
more columns, first first; drag a level by its handle (or focus the handle and
press Up or Down) to change which sorts first.

**Search** (or Ctrl+F / Cmd+F anywhere in the database: grid, board, toolbar or a
cell being edited, instead of the browser's find) searches every table of the
database, not just the one on screen, and does not filter the grid. Each table is
read once in the browser's engine with a "contains" test over its text columns and
its options' labels. Results are grouped by table: each shows the record's title
and, when the match is in another column, that column and the matched text
highlighted, up to 20 per table with a count of the rest. Arrow keys move through
the results and Enter (or a click) opens one: the database switches to its table
and the row is scrolled to and highlighted, or its record opens when the view does
not show it. Escape closes the search and returns focus to where it was opened
from. The term is kept while you switch tables.

A view's layout, Table, Board or Timeline, is chosen when the view is created. Creating a
view closes the menu and opens its tab immediately while saving. If saving
fails, the view shows **Retry** and **Dismiss**; retry checks whether the first
attempt committed before creating anything again. Columns
cannot be hidden, and they are added only from **Add column** after the headers or
a header's **Insert left**/**Insert right**. Dragging a column header's right edge
previews its width as you drag and saves it once you release (mouse or touch).
Switching views restores that view’s widths and column order.
Text cells wrap onto as many lines as they need, and their row grows to fit. A
Text column's header menu has **Don't wrap text**, which cuts its values off at
the column's width; **Wrap text** turns wrapping back on. Like widths, the choice
belongs to the view: a stored view saves it for everyone, and on All records it
lasts until the database is closed.
Header menus offer sorting, **Move left** and
**Move right**. On All records, moving a column moves it in the table for everyone;
a stored view keeps its own column order.
Where the host turns it on (CRM pipelines), a column's menu also has **Filter**: a
panel under the header with the filter's top-level conditions on that column (no
property choice), joined by the filter's And/Or, its own **Add condition**, and
**Clear**, which removes them. It opens with a row to fill in, unless the column's
first test needs no value (a checkbox's "is checked", a person or record column's
"is empty"); then Add condition applies it at once. A condition added there joins an
And filter, or an Or filter that already tests the column; any other Or filter
becomes one group with the new condition beside it, so the column narrows what
shows, and clearing the column brings that Or filter back unchanged. A funnel marks
the header of a column with top-level conditions, and its name reads "Stage,
filtered". Groups, including conditions on the column inside them, are edited in the
toolbar's **Filter**.

A board's **Board menu** (the **⋯** above its lanes, for anyone who can change the
view) holds its settings: **Group by** another single select, **Card title** (the
column each card is headed by, the table's first by default), the **Card fields**
a card shows, **Hide empty lanes**, and **Hidden lanes**, whose **Show …** items
bring a hidden lane back.

Boards use the Tasks board layout, with virtualized lanes and cards. Scroll
horizontally to reach more lanes; each lane scrolls vertically on its own. A card
or lane being dragged stays mounted while scrolling. After a card move, its
destination is revealed. Starting a new card reveals the lane's draft at the
bottom and focuses its title, including after the lane was offscreen.
If a move is refused, the card returns to its saved lane and order; other pending
moves stay visible until their own responses arrive.
A move is announced to screen readers once it is saved, by the name its card
showed ("Acme moved to Done."); a refused move, or a sorted board's drop whose
prompt is cancelled, is not announced.

Lane headers show a color or type icon, a name, and an adjacent record count.
Cards use the Tasks board's header, with wrapping titles and each configured field's
label above its full-width value. Unset fields show a dash. Cards without fields
do not render an empty property area.
Title editing keeps the displayed title's typography, wrapping, and spacing.
Cards have a six-dot drag handle; their custom fields share a CSS grid with the title
and align below its left edge. **Open record details** (the expand
icon) and **Move** controls appear on hover or keyboard focus and stay visible on touch
screens. Open, Move and Drag are named by the card's title as it shows it (a
company's or person's name, not its kind), and record details by its record's
name. Lane fills contrast with the surrounding panel in light and dark themes,
with a subtle outline.
The Group by, Filter, Sort, Search, and Board menu controls use the same rounded
medium-size icon buttons as Drive. View tabs and New use the shared Button styling.

A board has a lane per option (or person). Records without a grouping value are
currently omitted from the board; they remain available in the table. Drag a card within
a lane or into another lane; it moves at once, and moving it to another lane also
sets its Select value. The order is saved for everyone and survives a reload.
Switching boards during a save clears the previous board's temporary placement;
the response updates only the board where the move started. Verify both a successful
save and a refused move without changing the newly selected board's order.
A sorted board keeps the sort's order, so dragging a card asks **Remove sort to
arrange cards manually?**; **Remove sort** clears the sort and then places the
card. The insertion marker stays visible above the first card when reordering
within a lane. Drag a lane header to reorder lanes. Click an editable option lane's name to
rename it in place; the field keeps the title's typography, height, and position,
and grows with the draft up to the available header width. Enter or leaving the
field saves, and Escape cancels and returns focus to the name. Click its dot to
pick a color. The lane's **⋯** menu contains **Hide lane** and **Delete group**.
Deletion opens a confirmation dialog explaining that cells using the option will
be cleared, but records will not be deleted; **Delete group** uses danger styling.
**Hide empty lanes** remains only in the board's **Board menu**, with a right-side
checkmark when enabled. The card's **Move …** menu offers the same moves without
dragging. Focus follows the card: after a Move-menu move, a refused move, or the
sort prompt that move opened, it lands on the card's Move button in its lane. A
desktop board scrolls the whole card into view; a phone stays on the lane it shows. A focused card
scrolled out of view in its own lane does not pull the board back. Click a card’s title or field to edit it in place using the same editors
as the table. Card-field inline editors fill the value area below their label and
keep its width, height, and typography; longer drafts scroll inside rather than
pushing neighboring fields.
Inline field edits save on Enter or leaving the field. Each save changes only that
field. Invalid drafts stay local, and saving another field or refreshing column
snapshots keeps their draft and failure outline until corrected or cancelled. Card
field inputs have no separate outline; validation outlines the entire field pill,
including its icon, and remains visible after blur.
Empty configured fields are editable too. Text and number fields reserve a small
minimum width so empty editors do not shrink to the dash. Use the card’s expand
icon to open the record-details dialog with all fields and previous/next controls;
field controls do not start a card drag.

The taller **+ New** button at the bottom of a lane (or the lane header's **+**) puts an empty,
focused card title in that lane; nothing opens. Enter creates the card with the
lane's value and opens another empty card below it, so several can be typed in a
row; each appears in place while it saves. Shift+Enter creates the card and opens
its record. Escape, or leaving an empty title, cancels; leaving a typed title
saves it. From the keyboard, press **n** with focus on any card or control in a
lane, or Enter on a focused lane header, to start a card there. The toolbar's
**New** starts one in the first lane. The dashed **New group** panel at the end
of the board matches Tasks' hidden-lanes panel. Its **New group** button opens a
name field. Its right-aligned actions show **Cancel** followed by a filled **Add
group** button, which adds another option and lane with the next palette colour.
Escape cancels; validation and save failures keep the draft for retry.

A timeline draws one bar per record across its date-range column, on the shared
Gantt chart: an all-day range spans whole days, and a range with times starts and
ends at its exact times in the viewer's time zone. The chart is the whole view:
the record list drawer at the left starts closed (**Show timeline items** opens
it), and **Today**, grid settings and the **Timeline menu** sit at the top right
over the header, with zoom controls at the bottom right. A bar shows its record's
name, then, as room allows, its times (**9:30 AM – 4 PM** within a day,
**Oct 9, 10:30 AM → Oct 13, 5 PM** across days; all-day bars show none), then
its bar fields separated by middots. What does not fit drops whole from the
end (fields first, then times). A bar too short for its name, such as a one-day
bar at month zoom or a meeting at week zoom, shows the name beside it, to its
right, in muted text; it moves back inside once zooming in makes room. A bar
field cut short (each shows at most about 160px) does not move the name out.
Records with an empty range show a dashed chip with their name and **No
dates** in their row at today (now at hours zoom), kept at the nearest visible
edge when today is scrolled away; ungrouped, they sit under an **Undated**
heading. Clicking a bar or chip, or Enter on it (they are focusable in row
order), opens its record.
The **Timeline menu** (the **⋯** after grid settings, for anyone who can change
the view; above the message when the timeline has no time range column, or has
no records and the viewer cannot add one) chooses **Time range** (which time-range column the bars span), **Bar label**
(the column each record is named by, the table's first by default), **Bar
fields** (other columns shown after the name, in the order turned on), **Group
by** (**None**, or a single select or single person) and **Color by** (**None**,
or a select or tag column). A colored bar takes its option's color as a soft
fill with a solid left edge; a multi-valued cell tints by its first colored
option and shows the others as dots at the bar's right end, and an empty cell
or a removed or uncolored option stays neutral. A grouped timeline lists
every option as a collapsible group, even an empty one, then the records with no
value; undated records stay in their group. Zooming in
(Ctrl/Cmd-scroll, the zoom buttons, or **Hours** under settings' **Period**)
continues past days into hours: the header shows each day (**Fri, Oct 9**) above
hour ticks that thin out as you zoom out, midnights draw a stronger line, nights
and weekends are faintly shaded, and the today line becomes a now line with the
current time. **Today** then centers on the current time. Editors can drag a bar
to move it, or drag its left or right edge to change its start or end; the range
saves when released, and Escape cancels, with both ends shown while dragging.
All-day bars always move by whole days and stay all day. Bars with times move by
whole days at week and month zoom (keeping their times), by hours at day zoom
and by 15 minutes at hours zoom. Dragging a chip across gives its record dates:
the day it is dropped on, or an hour at hours zoom. On a grouped timeline, a
drag that starts mostly up or down moves the bar or chip into the group it is
dropped on (highlighted while dragging) instead of rescheduling it; with the
drawer open, a record's name drags between groups too. On touch, press and hold
a bar before dragging it; a moving touch scrolls. Drag across empty space in the
chart to create a record spanning those days, or at hours zoom those times in
15-minute steps; it opens once saved.
Right-clicking a bar, a chip or (drawer open) a record's name, or Shift+F10 /
the menu key on a focused one, opens its menu: **Open record**, **Edit time
range…** (the cell's date/time fields beside the bar), **Rename** (a name field over the
bar; Enter or leaving it saves, Escape cancels), **Move to group** (grouped
timelines; listed inline on phones), **Remove dates** or, on a chip, **Add
dates** (all day today), **Duplicate** and **Delete record** (confirmed first).
Viewers see only **Open record**. On touch, a **⋯** button at a bar's right end
opens the same menu. Right-clicking empty chart space offers editors **New
record here**: that day, or an hour at hours zoom, in the group of the row
clicked. The toolbar's **New** creates
a record spanning today and opens it. The date-range column cannot be deleted or
retyped while a timeline spans it; deleting the grouping, coloring or a bar
field column only drops it from the timeline.

Creating or changing a record can make it fall outside the current
filters. A saved-record notice offers **Open record** to inspect it without
changing the view. Its record dialog explains why it is outside the view; you can
continue editing there. The selected table and view are restored when reopening
or reloading the database, once the signed-in user's identity is available.
Views and card places are typed data in the databases service
(`TableDetail.views`, `GET /databases/{id}/views/{view_id}/positions`) changed
through `POST /databases/{id}/ops` (`create_view`, `update_view`, `delete_view`,
`reorder_views`, `move_card`); rows load by running the view in the browser's
engine, never SQL text.

## Undo and history

**Cmd/Ctrl+Z** undoes your own last edit to the database you are in, and
**Cmd/Ctrl+Shift+Z** redoes it: cell edits, added and deleted records, column,
option and view changes, and card moves, newest first, for this session. While a
cell editor or another text input has focus, the shortcut stays with its text.
Undo only reverts your change: an edit someone else made later is kept. Undo
and redo show no toast; the grid shows what the server returned, and a refused
undo drops off the stack. Deleting records, a column or an option shows a toast
with an **Undo** action. Deleting a table cannot be undone.

Undoing option creation refuses while any entity still selects the option,
including uses of a shared property outside this table. Later column metadata
edits, incoming row references, and board regrouping also protect collaborators'
changes. Mixed batches restore required options and columns before their cells,
then remove options the original batch created.

Undo refuses when the stored inverse cannot restore the whole affected scope:
legacy unversioned inverses, shared-option deletions affecting other tables or
entities, and removing positioned cards, their lanes, or their boards. Regrouping
a board with saved card positions also refuses undo. These refusals write
nothing; they do not report a partial restoration as success.

Every committed batch is journaled with its inverse. `POST /databases/{id}/ops`
answers `changes` (one journal id per table version), `POST
/databases/{id}/changes/{change}/undo` undoes one of your own (undoing the undo
redoes), and `GET /databases/{id}/tables/{table}/rows/{row}/history` lists a
record's changes, newest first, also after it was deleted.

## First database

When Databases is enabled and an authenticated user has no accessible databases,
the app creates one small **Getting started** example in the background. Its
**Ideas** table has Name and Stage columns and three cards spread across To do,
Doing, and Done. Its Table and Board views show the same records; the first
open selects Board. This example is created at most once per user. Retrying or
opening another tab never overwrites edits, and removing the example does not
cause it to reappear. The app waits for the feature flag and database list before
provisioning, and disabled users receive no starter database.

## AI questions and live answers

Open **AI** (`Database AI`) at the right of the toolbar to create a native chat in the adjacent split.
Its bottom composer contains a database mention and private context identifying
this database, its current table, and all its tables. Nothing sends automatically.
Type a question or requested change and send it using the normal chat controls.
Any chat, not only one opened from a database, can build databases: the assistant
has six database tools: `ListDatabases`, `DescribeDatabase`, `QueryDatabase`,
`SaveDatabaseQuery`, `SaveDatabaseView`, and `DeleteDatabaseView`.
`QueryDatabase` reads and changes rows and handles schema changes through SQL
(`CREATE`, `ALTER`, and `DROP`). The assistant reads the current schema before
editing and checks actual results before reporting success.
A supplied `databaseId` must refer to an accessible database before rows or
schema changes resolve. Valid selections still allow qualified joins across
accessible databases.

Query tool rows say what the query did in words (**Read Invites**, **Updated 3
rows in Guests**, **Changed Price to number**, or **Queried Party Planner**) and
never show the statement. Query tool results render inline. Their display menu switches between a table,
a scalar answer, or compatible bar, line, area, scatter, and pie charts. A saved-view tool result
offers **Open view**, which opens that database/table and selects the created view.
The same tools are exposed to agent sessions through the Macro MCP server.

In a document, channel composer, or the task/document creation composer,
`/query` → **Query** opens the question box with the AI prompt focused
immediately. New draft questions bypass the saved-answer viewport gate; a cold
module load shows **Opening database…** until the question input is ready. Saved
answers still load when they approach the viewport. The empty input rotates through example questions; a selected database
uses its actual table and column names. Typing hides these hints, and reduced-motion
preferences keep them static. Use the searchable source picker below the question to
choose a database; the entire chosen database is in scope, without a table
prerequisite. An explicit source also disambiguates databases with identical names
when previewing or refreshing an answer. **Automatic** finds a relevant accessible
database from the question with permission-checked schema discovery and inspects all
its tables. Only schema discovery tools are available to the question agent. The
host's SQL engine refuses writes, so asking a question never changes data, even for
an editor. Document questions use the specialized `/cognition/database-query`
endpoint. An explicit source with a loaded schema proposes SQL in one model call; the
browser's read-only engine validates and executes it. Automatic discovery reuses the
agent's final JSON when valid, avoiding a second formatting call. Both paths receive
the shared SQL dialect reference. A parse or name-resolution failure gets at most one
repair using the engine error; network and permission failures are never retried by
the question composer. Verify Automatic completes with live results; repeat with an
explicit source and an aggregate using an AS alias. Verify a failed repair keeps the
previous saved answer. Each endpoint request has a 90-second deadline. In DevTools,
`[database-query]` summaries separate generation, catalog loading, and browser reads;
`[database-sql]` shows row fetches and engine time. Backend spans record source mode,
model, tool count, discovery and formatting durations, and whether formatting fell
back to another model call. If matching sources are
ambiguous, the assistant asks for clarification. Type to search the
source menu, use the arrow keys and Enter to choose, or Escape to return without
changing it. The displayed source is checked against the query's actual table
dependencies. Single values default to an inline answer; multiple records become a
result table. Asking for a chart can produce a **Bar chart**, **Line chart**,
**Area chart**, **Scatter chart**, or **Pie chart**; the AI can also split one
series into colored groups by a column, or stack bars and areas into a total. The
answer's display menu offers the formats supported by its data; **View data** opens
the underlying result table. Hovering a bar, point, or slice shows a tip with its
label and value. Categories draw as horizontal bars, and dates draw on a time axis;
rows without a date are left off that axis with a note saying how many. When
column or line-category labels would print over each other, the axis labels every
nth one, and the tip still names each point. Columns too crowded for each bar to
keep a pixel draw bars at least a pixel wide, stacked as wider columns are, and
the tip lists the values of the column under the pointer, eight at most and then
how many more. A chart whose values
are all zero keeps a 0 to 1 scale. A line over a few days ticks each day once,
labelling the first day at its first point when that falls after midnight and
leaves its label room.
Missing values remain empty, and an unavailable chart falls back to the table with an
explanation. Charts copied
into documents stay live: only their query and chart settings are saved, never a
copy of the reader's results. **Insert answer** saves a new answer. In a document,
open **Details**, edit the original question or source, and click **Regenerate**
to replace that answer after the new query succeeds. A failure keeps the previous
answer. Drag the answer's bottom edge to resize its result viewport; the chosen
height is saved with the document. The resize handle also accepts Up/Down arrows. Results refresh
when their source tables change, and each reader sees only data they can access.
The AI supplies a short answer title independently of the original question.
Double-click that title (or focus it and press F2) to rename it inline; Enter saves,
Escape cancels. Renaming keeps the question and its saved query unchanged. A saved
query names databases, tables, and columns by their display names, so renaming one
it reads makes the answer fail until the question is updated.

AI document editing (the selection toolbar's **AI edit**, `EditDocument`) works with
database blocks.
It inserts a saved answer or chart from the `<m-db-query>` block that
`SaveDatabaseQuery` returns, can change an existing answer's chart type, title,
or height without changing its question, and can switch an embedded database
to another table or view. To check, have chat save a chart and add it to a
document, then select nearby text, choose **AI edit**, and ask for a pie chart; the same question
should redraw as a pie.

An existing document keeps its answer label when Databases is off and does not
fetch its database results; see [Feature flag](#feature-flag).

### Showing SQL

People never see SQL. Questions still compile to SQL and run, saved answers
still store it, and agents still write it through QueryDatabase, but the UI
shows only the question, the answer, and plain-words descriptions. There is no
SQL toggle, SQL editor, **Run SQL**, or **View SQL**, and a failed answer reads
like "This answer couldn't be computed: the column Price no longer exists."
instead of the engine's message. For development, start the web app with
`VITE_SHOW_DATABASE_SQL=true` (the env-only `showDatabaseSql` flag) to bring
back the SQL toggle and editor, **View SQL**, the raw error under **Technical
details**, and the server's summary on query tool rows.

SQL conditions may nest parentheses up to 64 levels. Deeper input returns a
parse error asking the assistant to simplify the condition.

## Sharing and files

**Share** opens Macro's standard sharing dialog. The owner can share with people
or channels and change or remove their access, and an owner on a team sets
**Team access** (view, comment, or edit for the owner's team; rows follow the
database). Databases do not offer a public link. **Share** and viewer avatars (other people currently looking at the
database) sit at the right of the split header, like other entities. From Drive,
the row context menu offers the same Share action, plus Rename (edit or owner),
Favorite, Copy Link, and Delete (owner).

The toolbar's **Database actions** (`…`) menu, beside **AI**, contains **Rename**,
**Import CSV**, **Webhooks**, **Download**, and owner-only **Delete**. Rename focuses the inline
title in the split header; Delete opens the standard confirmation dialog.
**Download** offers **Current table as CSV**.
Exports contain all records, regardless of the current filters. CSV uses column
labels and preserves text, quoted commas, and line breaks. A table that changes
during CSV export must be downloaded again so the file does not mix different
versions.

**Import CSV** in the `…` menu opens a preview and focuses the new table's name.
Confirm **Import** to create a table with the CSV's columns and records. Imported
values remain Text, preserving leading zeros and large identifiers; use a column's
type menu afterward to convert it. The limit is 8 MB, 100 columns, and 10,000 rows.
A failed response offers **Retry import** with the same request, so retrying a
completed import does not create a second table.

**Webhooks** (editors only) opens a dialog for the current table (a drawer on
phones). After a fresh list response confirms the table has no webhooks,
opening it creates the first webhook and shows its URL directly, with a copy
button and a `curl` example built from the table's columns. Automatic creation
waits while the list request is paused offline. If webhooks already exist, it
opens management without creating another. Changing the active table resets
the dialog to that table. **Create webhook** creates another URL or retries a
failed creation. The dialog stays open while creation is pending. Each new URL is
shown only once; copy it before closing. The list
below shows each webhook's token prefix and a delete button. Deleting the last
webhook does not create a replacement until the dialog is reopened. POSTing a JSON object to the URL inserts one row (an array inserts
one per object, up to 100). Keys name columns, ignoring case; `null` leaves a
cell empty; unknown keys or values that do not fit refuse the whole call with a
400 listing every problem. Number and percentage columns take the stored
number (0.25 is 25%); a trailing `%` is not accepted. The row is written as the webhook's creator, and the
webhook stops working if they lose edit access.

Browser examples: [desktop](media/database-webhooks/desktop.png) and
[phone](media/database-webhooks/phone.png).

## Side panel and activity

The split header's `Show Side Panel` toggle (or `]`) opens the shared floating details panel,
closed by default. It overlays the database without resizing its content; click
outside to dismiss it. **Details** shows the Owner and Created time. **Activity** (behind
the `enable-entity-activity-section` flag, like documents) lists who created,
renamed, edited, shared, trashed, or restored the database, with the same glyph rail
and folding as a document's Activity section. Every write is one entry: a cell edit,
a SQL statement however many rows it touches, or a schema change such as a new
table or column. Consecutive edits by one person fold into `made N edits`. Changes an
AI agent made read as the agent acting for the user who asked. The same entries
appear on `/app/component/activity`; clicking one opens the database.

Database awareness identifies each mounted client with a random peer ID while the
server supplies its authenticated user. Open the same database in two tabs signed
in as the same user: each should show the other tab's selection and name. Moving
or leaving one peer must not overwrite or remove another peer's selection.
Another viewer's selection is an outline in their color laid over the cells, and
their name sits above the selection's top-right corner, over the sticky header
while that edge is in view. Neither ever changes a row's or cell's size. Anyone
who can view the database shares and sees presence: a view-only viewer's label
shows an eye (`Lee is viewing`), and the server never relays them as editing.
Sign in as an editor and a viewer to check both directions; the viewer still
cannot change cells.
Refresh failures emit a `database.rows.read_refresh` span with the database ID,
table ID, and failure kind, plus a `database rows could not be refreshed` log.

Schema edits update their UI optimistically and finish after the write commits;
they do not wait for the background catalog refresh. A refused edit rolls back
its optimistic state when no newer cache update has replaced it, then refreshes.
A slow or failed refresh is not a reason to resend a successful mutation.

## Checking large tables locally

Use synthetic records on an isolated local stack and the
[database profiling harness](../../apps/web/scripts/database-profile/README.md).
Table views without formula columns filter and sort all stored records on the
server before fetching pages of 500. Scroll near the bottom or choose **Load more**
for the next page.
The footer reports loaded records while more pages remain. Only visible grid
rows are mounted, so count loaded records separately from DOM rows. Test a
filter whose matches occur beyond the first page, and a sort whose first record
would otherwise occur near the end of the table.

**New** opens the blank row even in a long table. A duplicated record outside
the loaded rows opens its record panel. A saved-record notice can also open a
record that is not loaded; this does not mean it fails the current filters.
Arrow keys and Tab must reveal and focus cells beyond the visible window.

Boards, tables containing formula columns, and arbitrary SQL still use the
existing engine reader with its 20,000-record cap. The engine computes formula
values before filtering and sorting. Board lane/card ordering is applied to that
result; check the incomplete-results notice when auditing those surfaces.

After loading, switch between tables and views several times, edit a cell,
open a select picker, add and delete a temporary record, and scroll. Confirm
that edits preserve focus and that background refreshes leave the grid mounted.
Count a browser crash or the database error boundary as a failed run, even if
the grid appeared before it. Keep heap/CPU profiling runs separate from timing
runs, and preserve existing local data.

### Embedded database editors

In a document, `/database` picks an existing database or creates one, then
inserts its expanded editor.
Selecting an existing database from `@` inserts a compact chip. Its expand icon
opens the editor. **Collapse** returns it to a small mention. Cell and schema
edits use the same database grid and authorization as the standalone app. The
document stores only the database reference and selected table/view, never a
copy of its rows. See [Databases in documents](documents.md#databases-in-documents).
Opening a row there (its row-number button, **Open record**, a board card, or a
timeline bar) opens the database in its own split at that table and view, with
the row highlighted or its record panel open; the card shows no record panel of
its own. A record just created in the card still opens in place, and so does
every record where the card has no splits to open into (call chat).

The shared editor also runs under a host's `DatabaseProvider`, using schema reads,
row queries and operation batches from that host's API. Verify cell edits and
column edits on the host surface, not only in the Macro database block. A host
without schema-edit permission offers no add, rename, delete or type-change
actions. Board card dragging requires a supplied position writer; a board without
one is still readable and must not report a successful move.

For local UI regression coverage, the database browser fixtures include an API
host with no Macro database entity. Its reads are paginated and its edits pass
through the same controller used by the database block.
