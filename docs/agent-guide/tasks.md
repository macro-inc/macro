# Tasks

On touch, **Show sidebar** stays on the left while **Search** and **Filters** float on the right over the full-height list with a list-local top fade. The initial chrome inset, tutorial, warning rows, and touch column headings scroll with the tasks. Above 720px on touch, the task or project list remains left of an empty or selected detail preview. At every touch width, Show sidebar opens navigation (task views, projects, saved views) in a sheet; there are no view pills.
Search uses the same 40px glass island as Filters. Tasks and Projects lists reserve the greater of the bottom safe area and floating controls, plus 16px, so the final row can scroll fully clear of them.

## Dependencies and blocked tasks

- Edit **Blocked by** to choose prerequisite tasks, or **Blocking** to choose tasks that depend on the current task. Both directions use the existing task picker, in a desktop popover or phone sheet.
- Desktop dependency pickers use a roughly 320px menu, clamped to available space. After a short pointer or keyboard highlight delay, a viewable task opens one preview anchored beside the menu, right first and flipping left near an edge. Moving across rows updates that preview without closing it. The default highlight alone does not open a preview; inaccessible references stay opaque. Phone sheets keep their existing layout without previews.
- Adding or removing a link updates both tasks immediately. Dependency saves send only the tasks ticked or unticked in that draft, so a teammate's concurrent unrelated link survives. Failed writes roll back both sides and the pending picker selection. Adding Blocked by requires Edit on the current task and View on its blocker; removing a blocker needs only current-task Edit, including hidden blockers. Blocking changes require Edit on the affected dependent. Both pickers require Edit on the current task. Retained inaccessible tasks do not prevent unrelated edits. A refusal names a task only after a fresh authorized read identifies the denied side; hidden or unavailable tasks use a generic access message. Dependency links grant no access.
- Blocking hides cached Quick Access tasks only when a known grant is View-only. Missing, unknown, or unavailable permission metadata keeps rows visible for server authorization; selected references always remain removable. Only dependency pickers refresh optional cached grants. More options load on scroll without a separate authorization request. **Retry options** retries a failed cached page. The server authorizes every save, including offline changes.
- Both dependency pickers omit new choices with Completed/Canceled status categories, including future custom done statuses supplied by the authorized catalog. Existing finished links stay visible and removable. SDK, agents, and imports still accept finished-task links.
- Status, Blocked by, and Blocking stay attached to tasks and do not offer **Remove from entity**. Clear relationship values through the task picker instead; custom properties retain their removal action.
- A failed dependency read hides known values and shows one warning **Couldn't load** pill in that dependency row, including Details and task-list cells. Its tooltip names Blocked by or Blocking. Click to retry only dependency reads; the retry icon spins until the request settles. Status menus use one menu-styled row with Retry at the right. Each error episode is announced once, without repeated announcements while retrying.
- The real status icon receives a red blocked mark from authoritative dependency facts. Completed and Canceled tasks suppress this decoration without changing their actual status. Completed and Canceled prerequisites resolve blockers in server facts, completion admission, and offline replay; reopening a prerequisite updates its dependents.
- Title pills show Blocked by while blocked, and Blocking while the current task and a readable dependent remain open. The Details panel orders Status, Blocked by, Blocking, Due; it retains closed blockers in a neutral pill and offers empty add controls. Pills cap at 16rem or the narrower value cell and truncate long titles, with the full task title available on hover or keyboard focus. Dependency picker rows and pills share the live task preview title, so renames appear without reopening the picker. Rows retain their available search label while a preview loads or fails; explicit denied or deleted results show only an unavailable task and lock. Lists and boards show the status decoration without separate dependency counts.
- Hovering Blocked by or a status's blocked mark opens the standard Blocked by property card. Badge reads start only after the shared hover delay; completing, canceling, or unblocking the task releases those reads, and reopening requires fresh hover intent. Hovering Blocking opens only that property's dependents. Empty cards never open. Cards share normal property spacing, icon/name headers, dividers, and the opaque menu surface, without a chain or current-task row. Readable task rows are buttons using the app's normal navigation: click opens the task, Shift-click opens a new split, and touch uses the same chip behavior. Hidden tasks show only a lock and never reveal their names or individual completion state.
- The status menu keeps the app's existing search and option presentation, including hidden touch search. Its added Blocked by rows use the same task-opening buttons with separate tooltip-labeled Remove blocker buttons that never navigate. Remove controls fade over row content on hover or keyboard focus and stay visible on touch. Completed is disabled only when authoritative blocked state and resolved owner policy prove the restriction; unknown policies remain server-enforced.
- **Settings → Blocks → Tasks** shows your editable personal completion policy and, when you belong to a team, a separate team policy. Only team members see Personal and Team section labels; users without a team see the setting directly, without explanatory copy. Team owners/admins can edit team policy; members see it read-only. Both default off. Unshared task creation suppresses inherited team/public link defaults. A task pins its personal or team controller when created: later sharing and membership changes do not change its policy scope. Missing controllers default off without switching scopes. When enabled, every backend Status writer rejects blocked completion; **Open blocker** opens an unfinished prerequisite in the app's split layout after rollback, without reloading the page.
- Self-dependencies and direct two-task cycles are excluded from both pickers using the current task and every ID in the opposite canonical relationship, including opaque and completed references. Existing selections stay unchanged when adding another task. The server still rejects self-dependencies and direct cycles after races; longer cycles are allowed. The fallback error says **These tasks already block each other**. Deleted prerequisites no longer block a task; losing access hides their details without changing the dependency.
- If unreadable prerequisites prevent proving an optimistic unblock, the badge stays conservative until the authoritative response arrives. The completion guard uses the full canonical dependency graph, not the viewer's redacted prerequisite list.

Search keeps its original result order and index-based filter membership while refreshing dependency and Status assignments; unrelated properties stay intact. Apply canonical Status, Depends On, and Blocking assignments before view predicates. An authoritative cleared Status is not completed. Hydrate dependencies in 500-ID arrival-order batches, retaining unchanged batch identities as pages append. Read the batch source's non-suspending pending accessor for loading state, never its data accessor. If dependency enrichment fails, search rows remain available without enrichment badges. Primary search failures still show the normal list error. A later successful dependency refresh restores badges.

## Surface

The main Tasks list (List layout, not project or CRM task lists) starts with the Tasks `TutorialRow` (from `features/video-tutorials`) once that video is in its catalog; it sits outside the virtualized rows, so list keyboard focus skips it. Enter on it plays or dismisses the tutorial instead of opening the highlighted task; any other button or link beside the task rows (a sidebar view, a column header, **Filter**, **New**, a group's **Retry** after more tasks failed to load) also does what a click does, a button inside a task row that a click left focused (its checkbox, status or priority) still leaves Enter to the list, and the arrow keys bring the keyboard back into the list (the list controller's `element` option).

`Go to Tasks` → `/app/component/tasks`. Task views: `My tasks`, `All tasks`, and `Created by me`.
The single-row desktop header contains the title, `Filter`, a separate
`Task layout` single-select icon group for `List`, `Board`, enabled `Tree`, and
enabled `Gantt`,
`Sort`, `Group`, `New`, and an expandable Search icon
(`Ctrl+F` opens it). A pane too narrow for those actions hides the layout
group, then Sort and Group, before New or Search would leave the pane; each
comes back once there is room (`s` sorts only while Sort shows). With
`enable-task-columns`, one **Display** button stands in for the layout group,
Sort and Group ([Display menu and columns](#display-menu-and-columns)). The active-filter count sits beside the filter icon inside
its button, without overlapping the icon or the group border;
the filter uses the legacy compact option rows and searchable Assignee, Created by,
Project, and Tags submenus. They use the [shared multiselect dropdown pattern](ui-conventions.md#multiselect-dropdowns):
clicking a row or its checkbox toggles and stays open, Enter adds and closes, and
Shift/Only selects just one option and stays open. Escape dismisses the menu.
Assignee uses the team/agent roster, then the outsiders you assigned on this
device, and retains selected outsiders. Created by
loads bounded personal windows only while its submenu or mobile accordion is
open; search starts a new list and scrolling loads further pages, without losing selections. Assignee shows one Me row for the viewer and recognizes existing fixed-self selections
without rewriting them; Created by retains separate semantic and fixed-self options.
Unavailable selected IDs remain selected, and Only changes its own group without
clearing other restrictions.
With Projects enabled, Project offers accessible task projects (not Drive folders),
including read-only projects, with their existing cube icon and name. Search and
Next options use the same paginated source as the project picker; selected projects
stay available across pages. Multiple projects are ORed and combine with other
facets using AND, including in text search and saved views. A project's own task
list hides this redundant facet. There is no No project filter because the search
API cannot express project absence. AI does not resolve projects: choose these
manually after applying an AI filter. Verify selection, clearing, save/reopen, and
search in both the desktop menu and phone filter drawer.
The top of the `Filter` menu is a `Filter with AI…` textbox, focused when the menu opens: type a plain-English
description such as `urgent and high priority tasks that are not completed` and press
Enter. It replaces the current selection with the matching Status, Priority, Assignee,
Created by, and Tags options (exclusions on Status/Priority become the complementary
options; subject matter such as `about billing` lands in the search box), then closes
the menu. People are extracted as names/addresses, then resolved independently of
suggestions; the model never receives the personal directory. A unique full name
wins before unique first-name matching. Comma-bearing names stay one reference,
and complete addresses cannot match someone else's display-name alias. Unknown,
ambiguous or incomplete offline people block the whole plan without changing the
current filters; rephrase with a full name/address or retry after reconnecting.
Account/session replacement, navigation and intervening filter/search edits discard
late replies. Other partly supported requests keep the menu open with a muted note;
requests mapping to nothing keep the typed text and show a red error. The box keeps
focus while you type even if the pointer drifts over the rows; ArrowDown moves into
the rows and hovering a submenu hands focus to it as usual. The mobile drawer has no
AI box.
Search the Tasks or Projects list from the header's expandable Search icon; the
desktop sidebar has no search field.
The desktop sidebar and toolbar `New` menus offer `Task`, `Subtask`, `Project` (when
Projects is enabled), and `Tag`. Task and Project open their existing composers;
Tag opens the tag editor, with personal scope selected and team sharing available
when the user has a team. The Projects list uses the same menu. The collapsible
**Projects** section contains **My projects** (assigned to the viewer), **All
projects**, and **Created by me**. Its plus opens the project composer.
Saved project views follow those built-in views inside the same section, with
**Create view** last. Saved task views likewise follow the built-in task views.
Both lists appear in the shared desktop sidebar and **Show sidebar** touch drawer.
On desktop, drag section headings, or focus their Reorder control and press
Up/Down, to save a different per-account order locally. Built-in and saved task
views move together as one unnamed group; saved project views remain with Projects.
Projects has no separate dock/More destination, PillTabs, or saved-view selector.
The Tasks dock button stays selected while browsing projects. The project list's
floating **Project** action opens the initiative composer, not the Drive folder
dialog. Search and filters sit on the right of the header, with navigation on the
left; the Search projects hotkey focuses the same expandable field.
On desktop, Enter on a focused button beside the project rows (the header's
Sort, Group, Filter, layout and Search buttons, the selection toolbar's
**Clear**) or on **Load more projects** does what a click does instead of
opening the highlighted project, and the arrow keys bring the keyboard back
into the list (the list controller's `element` option).
The filter button
opens Sort, Group, Status, Priority, Assignee, and Due date controls. Project rows
keep Status, Priority, Assignees, Due date, and Updated columns on desktop/tablet.
A 14px progress ring follows the project name; hover or focus reveals its count.
Headers become icons at 840px and below. Updated fades and collapses over 160ms
at 600px, without animation under reduced motion. Phone rows use the same 44px
grid and narrow insets as tasks, with Status, Priority, and a lead avatar trailing.
Unassigned projects use the same dashed-user No assignee placeholder as tasks.
Opening a project
pushes its detail and Back returns to the collection. Project scope applies
before pagination and cannot be removed by clearing editable filters.
A project's title menu and its row menu (desktop right-click, touch long-press)
offer **Favorite**/**Unfavorite**; a row menu acts on the whole selection. The
sidebar **Favorites** section lists favorited tasks, projects, and folders in
favorite order. A project favorite opens its Tasks project page (Shift-click: a
new split); a folder favorite opens like it does in Drive.
On touch, the Projects section also appears in the sidebar sheet; its plus action
opens the project composer even while collapsed. Project breadcrumbs retain the
selected view when returning to the collection.
Cached project rows remain available through offline/background refresh failures.
Cache misses, server/permission errors, and failed continuation requests retain
failure and retry controls.
Project list rows, project breadcrumbs, task project chips, and project pickers
show the saved icon and color. With the normalized cache active, Apply updates
these surfaces before the save completes, without changing project recency or
refetching their pages; resetting appearance restores the default project icon.
Opening a project shows a content-shaped skeleton while its data loads: title,
wrapping property pills, description, and discussion for Overview; toolbar and
rows for Tasks. The mobile skeleton uses the same compact insets as the content.
The description has its own subtle three-line skeleton while its collaborative
editor initializes; the project title, properties, and discussion stay visible.

**Project templates.**

With `enable-project-templates`, desktop and phone project composers offer a
Template picker, New template, and Edit. Template triggers remain visible while data loads; loading stays inside the open menu without suspending the surrounding composer. Template editing opens independently;
cancelling preserves the project draft. Choosing a different template confirms
replacement of edited fields. Templates are personal or team-owned. Both editors have a bare neutral layout icon and a wide 120-character name with matched placeholder sizing and a neutral underline that accents on focus. Sharing appears only in the footer. Empty names disable Save. No ownership menu or editor avatars appear. Dirty Close, Cancel, Escape, and outside interaction ask before discarding; pristine editors close directly. Delete template sits in the header as text on desktop and a trash button on phones; Cancel/Save stay in the footer. No starter editor, list, or section appears in the web UI; stored blueprints and empty-starter templates remain supported.

The date popover uses one flat searchable list of fixed dates and relative rules. Typing 10 offers 10 days, 10 weeks, and a fixed calendar day. Relative rows show the calculated date at right; nonzero multiples of seven display as weeks, and negative offsets read before the anchor. Custom date opens the calendar and Clear date removes the value. Phone sheets fill the available height; Cancel discards tentative picks and Done applies them. New start defaults use apply day. Relative project due dates follow draft start or apply day when unset. Editing a composer date detaches that draft date only. Verify keyboard navigation, clearing, fixed/relative switching, and live recalculation after changing project start.
Start and due stay adjacent on one row without duplicates and show only their values once set. Start rules read Immediately, Day after, 3 days after, or 1 week after; due rules read Start + 2 weeks or Start + 3 days. Full rules stay in tooltips. When used, Relative to start, and Fixed date group headers make rule types explicit, with muted resolved dates. Date menus name their target property on desktop and phone; unset pills use standard dimmed property placeholders. Custom date and Clear date stay pinned below scrolling options. Current values retain their checkmark. Deletion removes cached choices immediately and restores them on error.

The project title menu's **Save project as template** captures its fields and
current open tasks, converting dates to offsets. A loading toast appears at once
and shows until the capture finishes. More than 100 open tasks fails
without truncation. A partial creation reopens the failed draft with progress and
read-only fields; **Retry creation** finishes the same project without duplicate
starters, including after its template is deleted. **Clear Draft** explicitly
starts a different project. Verify desktop and phone picker, authoring, capture,
and retry flows.

Priority groups appear in **Urgent → High → Medium → Low** order, followed by
the unset-priority group, in desktop and mobile lists. Verify this order
before and after refresh; item sorting is independent.

Task lists, including project and CRM task lists, load a group's next page when
the end of that group scrolls into view, with a spinner row instead of a
`Load More` button. A failed
page shows `Retry` in that row and stops automatic requests for the group.
ArrowDown waits on a group's last loaded task until the next page arrives; after
a failure it continues into the next group. Collapsed groups load nothing. A page
that arrives after you scroll past its group must not move the rows on screen.
Verify a group with more than one page in both the
regular Tasks list and a project task list (scroll and ArrowDown). Both must use
the parent Soup query's continuation owner; reaching
the last page removes the group's paging row without hiding already loaded tasks.
Refresh a group containing at least 11 tasks while delaying its continuation
response: every already loaded continuation row should stay mounted, with no
brief collapse to the first 10 rows. Verify both background and explicit refresh,
including a changed cursor and a failed later page. Retrying should replace the
old pages; changing projects or filters must discard the old scope immediately.
The sidebar has no Tags section: filter by tag from the `Tags` group of the `Filter` menu,
and switching tabs clears it like any other filter. On touch, the tabs
are in the sidebar sheet; its Show sidebar button comes first, then the
sliders button opens one drawer containing Sort, Group, and
Filters (including Tags). The mobile bottom dock has **+ Task** and Search,
with no floating Ask AI input.
Mobile does not show the separate layout, sort, group, and filter toolbar.
Use the compact sliders drawer for task-list controls; project task lists use the
same drawer. Mobile supports List only. Opening a Board, Tree or Gantt link, or
restoring one of those layouts, automatically selects List and replaces that host's
layout URL parameter without adding history or clearing search, sorting,
grouping, or filters. Desktop supports List and Board, plus Gantt when the
`enable-gantt` flag is on (by default on a local stack; set it there with
`just flagpig set enable-gantt on|off`). This flag also gates project-task and Projects collection timelines. When the flag is disabled or still loading,
saved Gantt layouts and Gantt URLs render List without clearing the selected
layout, so enabling the flag restores Gantt. Tree follows the same
rules behind its own flag; see [Tree layout](#tree-layout).

**Keyboard:** **H** and **←** collapse the focused item or its parent group.
On a focused group header, **H** collapses only that group; pressing it again
does nothing. Typing H in a text field remains ordinary input.

In the Assignees property picker on a row, detail view, or composer, keep focus
in the search field: Down/Up moves the highlighted person and Enter toggles that
person. Typing filters the list; Escape dismisses even when there are no matches.
Check both the dropdown and touch-sheet hosts. The desktop Assignee filter
submenu also navigates with arrows; its Enter selects and closes. Phone filter
drawers keep their existing searchable checkbox sections.

New accounts are seeded with three sample tasks (`Intro to tasks`, `Advanced task features`,
`How we use tasks at Macro`).

The Project column shows the linked project's name when one project is assigned,
and `Project` when empty. Multiple linked projects show an item count.
Long assignee and project names truncate within their columns; hover the cell
to read the full value. On desktop, an assignee's hover card in a list row or a
board card offers **Filter by <name>** for each assignee, as a tag chip's card
does for its tag: it replaces the current filters, the default status filter
included, with that one assignee and keeps the tab, so on **My tasks** it lists
the tasks you share with them and on **All tasks** all of theirs, completed ones
too. A filtered assignee outside the team keeps their
name in the Assignee filter. Project hover cards offer the same
**Filter by <project name>** action in list and board cards, replacing the current
filters with that project while keeping the tab. The Project filter menu shows
the selection and can clear it. Empty projects offer no shortcut. Both shortcuts
stay desktop-only; touch uses the filter drawer.
Editable property controls use ghost-button hover styling. Empty values are
dimmed, without adding opacity to the already-muted No priority icon. Folder
and assigned Project hover cards put their heading above the value; empty
Project keeps its simple one-line message.
Folder pills keep their link color and become circular when icon-only. When the
title area runs out of room, the folder path collapses to a clickable icon with
a full-path hover card first. Show at most three individual tag chips and keep the
rest in the existing overflow chip. As space shrinks, move more chips into
overflow one at a time before truncating the title. A task with only one tag
keeps that named chip, including on phones, rather than showing “1 tag”.
Open the overflow to edit all tags; hover it for hidden-tag names and filter/edit actions.
The overflow chip reads “N tags” when it represents all tags, or “+N tags” when
individual tag chips remain visible.
An open picker or nested tag editor stays mounted while resizing or when a
sorted insertion moves its chip into overflow. Keep the active chip within the
visible-chip cap until closing, then restore normal order. Live tag refreshes
retain staged picker changes while accepting remote changes and deleted tags,
including when a failed tag deletion restores its option. Add tags in a
constrained row and close the picker: excess tags must enter overflow without
resizing or reloading, restoring title space before truncating it. The share
indicator remains immediately beside the title whenever it is shown.
Compact desktop rows keep tags after the title and before the trailing properties;
phone rows retain the single tag or collapsed multi-tag chip instead of dropping tags.
Tag pills keep their compact height on touch.
Task rows order trailing properties as Due date, Project, then Assignees on
desktop and phones. List Due date icons use 12px on wide rows and the shared
16px icon size in compact columns. No due date uses a slashed calendar in rows,
property pills, the Properties panel, board cards, and group headers; populated
dates keep their calendar icon. Compact rows show both avatars for exactly
two assignees; larger groups show the first avatar
and the remaining count. Compact assignee slots reserve their width and keep the
first avatar anchored left, so a second avatar or count grows only to the right
without shifting Project or other properties.
Desktop and tablet rows keep the compact column grid and its header at every
pane width; only phones use the headerless narrow row layout. At list-container
widths up to 840px, Project, Assignees, Due date, and Updated headers
become icons with hover/focus tooltips and accessible names. Project occupies 32px
and Assignees 44px. The assignee header aligns with the first avatar. Updated
fits its full header and sort arrow, with a 56px content minimum for single-line
timestamps. At 600px, Updated fades and collapses over
160ms to leave more room for the title. Hidden Updated and Created by
columns reserve no width or spacing; visible cells own their 8px leading inset.
Reduced-motion preferences disable the transition. Visible timestamps stay on one line, and
Updated remains sortable except during a main Tasks or project text search. Created by is the final column, with a 16px avatar above
840px and a 20px avatar at compact widths, plus a 16px gap after Updated. Its header
keeps a 16px user-plus icon with a “Created by” tooltip on hover or focus. Owner names and the column label
stay accessible; names remain available on hover. The creator header and avatar
stay visible above 600px and hide alongside Updated at 600px. Shared tasks show the
shared badge next to the title only while the creator column is hidden.
The Projects collection reuses a single Due date column and hides Updated in compact panes.
Property controls retain their selected values in accessible names when compact styles hide the text.
The project pill beneath a task title shows the project icon and name without
a `Project:` prefix. It and the Project row in the Properties side panel split in
two once a project is set: the name opens the project (shift-click for a new
split, and an already open project is focused instead of opened again), and the
caret changes the project. Hovering the name turns its icon into an arrow. People
who can't edit the task get the name alone, so they can still open the project.
An empty or unavailable project keeps the plain pill, and composers never split it.
Every picker that changes a task's Project (the task composer on desktop and
touch, the pill beneath a task title, the Properties side panel, board cards)
ends with a create row below the list. With nothing typed it reads **New
project** and opens the project composer in a dialog (a drawer on phones); the
dialog stays open until the server creates the project, which then becomes the
task's project, and a failure keeps the draft with the reason. A typed name no
listed project has reads **Create project “<name>”**: the project is created at
once, shared with the team, and selected. The row and bulk **Set project** menus
list existing projects only.
Other single-value entity rows in the Properties side panel, such as Parent Task
or a custom property holding one contact, company, document or project, split
the same way: click the name to open the item (shift-click for a new split; an
item already open in another split is focused instead), and use the caret to
change it. People who can't edit get the name alone.
The property pills beneath the task title run Due date, Project, then
Assignees; the task's agent pill (or **Assign to agent**) comes next. Due date has no `Due date:` prefix and uses a 12px desktop icon.
On touch devices, these pills use 16px Status, Priority, Due date, and Project
icons, including empty values. The tags selector in that row has a 36px minimum
touch height.
Task-list tags and property icons retain their separate compact sizing.
Empty values in the Properties panel show No status, No priority, Unassigned,
No due date, No start date (with start dates), or No project with the shared
empty-value icons; custom fields show Not set. Click the empty value to open its existing picker or inline editor.
The Properties panel also uses 16px Project icons on touch, for both assigned
and empty values, without changing desktop sizes.
People who can use CRM (signed in, in a team with CRM, with access proven: the
people who get the composer's **Customer / Contact** pill) also see
**Companies** and **Contacts** on every task, on desktop and in the phone sheet,
empty until set: each row's **Add** opens its company or contact picker, and the
first pick saves the property. They are the first list rows, above Subtasks,
Depends On and Relevant Docs, and offer no remove action until they hold a
value; removing a set row, or its last value, brings the plain empty row back,
on a phone too. Neither is pinned below the title by default, and the panel's
**Add property** doesn't offer them.
Signed-out viewers, people in no team, and members whose access is denied,
or whose first check is still running or failed, see neither row, even on a
task that holds a value or once held one, nor a Companies or Contacts pill
pinned below the title, and **Add property** doesn't offer them either; the
values stay stored. The rows appear once the check proves access, and a later
re-check keeps them until it proves a denial.
Enter activates a pill or any other document control holding focus, including one
that gets focus back when its picker or menu closes, however it closed. After a
mouse click on a control, Enter still moves to the editor. Tab reaches an editable
property's pill directly, so its hover card opens on hover only; a read-only
property keeps a stop that opens the card.
Wide desktop task rows and group headers share their leading icon alignment.
Task group headers retain their wide-layout caret-to-content gap at every list
width, including phones: 8px in the Tasks header and 10px in the next-soup header.
Their padding and the spacing between the value icon, label, and count stay
unchanged; the value-icon slot keeps its width when the pane narrows. Long labels
truncate on one line. Group-header caret containers stay square around their
16px glyphs, with 16px status and priority icons. Desktop list insets follow the
list container: 8px below 640px and 12px from 640px; phone insets remain 4px.
In grouped task and project lists, desktop group headers stay pinned at the top
of the scrolling pane until the next group pushes them away. Touch group headers
scroll with their rows rather than pinning; collapse and expand work on both.
Phone task rows have 44px row height and an 8px unread-dot rail without a checkbox
column. The rail stays reserved on read tasks so titles do not shift. Status and
priority controls retain their 36px touch targets; selection highlighting and row
selection behavior remain available.
Click or tap the leading status or priority icon to edit without opening the task.
Status icons are 18px on desktop and phones; priority icons are 16px on desktop
and 20px on phones and never flex-shrink. Phone tap targets sit edge-to-edge.
Priority comes first, then Status directly beside the title. The shared badge follows with
4px of layout spacing and its existing internal padding. Their pickers replace
the separate Status/Priority columns and duplicate trailing mobile pills; Project
and Assignees stay on the right, with 20px phone icons. Empty assignees use a filled
person in a dashed circular frame. Empty priority shows the same wide ascending
bars as Low/Medium/High, with every bar at 30% opacity. Urgent shows a rounded
square with a transparent exclamation cutout. Completed and Canceled use filled
discs with transparent check and cross cutouts. Set projects use a cube; empty
projects use its corner-dashed counterpart. Not started stays a neutral hollow
ring without shadows or highlights; In progress and In review add counterclockwise
half and three-quarter pies from 12 o'clock. Current status colors and icon
dimensions stay unchanged.
Backlog (dashed ring) and Duplicate (the Canceled disc) are system statuses too:
every Status picker, filter, facet and `status:` operator offers them, open-task
tabs and `status:open` include Backlog, and Duplicate counts as closed. A task on
a team or personal catalog shows its option like the system status it was copied
from, or like the first system status of its category.
A status given a color in Settings > Tasks shows that color wherever it is drawn:
icons in rows, menus, previews, search results and the calendar, group-header
tints in List and Gantt, Board column icons and activity pills. A status without
one keeps its category's theme color. Filters list the system statuses, so they
keep the theme colors, and the calendar session rail follows the category.
The property edit menus use 16px status and priority icons on desktop and mobile,
including empty-value options.
Each status has its own `task-status-*` theme color, shared by task icons and
group-header tints. Completed defaults to accent; explicit Completed theme overrides
remain available. In the theme editor's **Task statuses** section, change a status
color and verify its icons and group-header tints update together in List and Gantt,
while Board column icons match and global warning/success colors stay unchanged.
In Progress defaults to amber blended with the theme's foreground: 20% foreground
in dark mode and 15% in light mode. Check the icon's legibility against the list,
menu, and board surfaces in both modes; custom status-color overrides stay intact.

Click a task row or favorite to replace the list with the editable task document. Its top
bar shows the originating task tab as a text-only return breadcrumb,
followed by the task name and actions, Share, and the Details/Properties side-panel
toggle. The return label matches the task title's font weight in both wide and narrow
layouts. Narrow splits also show a close button when multiple splits are open. Choose
the originating tab breadcrumb, a task tab, or a tag to return to the list.
Shift-click a row or favorite to open it in a new split
instead. Keyboard list navigation only moves focus; press Enter to open the focused task.
Deleting a task from its own page leaves it the way Back does: to the list it
replaced, or whatever its split showed before it. When nothing came before it,
its split closes if others are open, and a lone split shows the task list.
Neither the app's nor the browser's Back and Forward reopen it in any split.
Standalone task pages on phones keep their existing return destination: the most
recent list, or Home when none precedes the task, with the same history cleanup.
Phone links from Tasks, My week, and Team replace their redirect entry, so Back
leaves the task without redirecting to it again. Deleting its row from another
split closes an otherwise empty task pane; history and reload do not reopen it.

Status and Priority values use 12px icons beneath the opened task's title on
desktop, 16px on touch, and 16px in the Properties side panel.
Number, text, and link values in the Properties side panel edit in place. Enter
saves and Escape cancels, and both return focus to the value, or to **+** on a link
list, so the keyboard stays on the row. A failed save leaves the field open and
focused. Tab or a click elsewhere saves and leaves focus where it went.

In the task's Properties side panel, hover or focus a row for **Pin below title**
or **Unpin from title**. Pinning adds the property to the title row; unpinning keeps
its saved value and the side-panel row. The title pill's hover card also offers
**Unpin** as a filled icon-only button with a gap: beside the value in a row,
or beside the key above a full-width divider in a column.
Status, Priority, Assignees, and Due Date are pinned by default, with Project when
enabled. Defaults apply only when the task has no saved pin list; customized pins
stay unchanged. Unpinning a default preserves the other pins, and clearing all pins
stays cleared after reopening. The empty Project placeholder can also be pinned or
unpinned without creating an assignment; its pin follows the real assignment when
one is saved. Builtin task properties cannot be deleted from the title or side panel.
At creation, the first shared task snapshot pins the visible composer fields and default task pins,
including custom fields with no value. Empty selected fields persist as task-owned assignments,
so every authorized task viewer sees and can edit them according to their task permissions.

Property edits should update the visible task before the save finishes. To verify,
delay the GraphQL mutation and change Status, an existing Priority, and an unset
Priority in the list and task detail. In a view grouped by that property, the task
should move groups and update both counts immediately. Reject a save to check that
the value, group membership, and counts all roll back without refreshing the page.

For tags, include a task with no prior tag assignment. Delay
`UpdateEntityPropertyOptions` and the following `EntityProperties` query: the tag
should appear immediately and stay visible through both responses in the list,
task header, side panel, and a reopened picker. A rejected save should remove only
the optimistic tag. Repeat with an existing assignment and with removal.

## Due dates

Tasks lists and boards offer **Title**, **Status**, **Priority**, **Due soonest**,
and **Due furthest away** sorting alongside Viewed, Updated, and Created. Title
reads A to Z case-insensitively, punctuation before digits before letters ("1. Intro" before "10. Wrap"); picking it again reverses it, and the list's
**Task** column header selects and reverses it too. Status
follows stored option order; Priority puts urgent tasks first. Missing values
stay last. Property- and title-sort ties use newest update, then descending task ID.
Text search retains its existing ordering and flat list results; clear search to sort.
While searching, the desktop header hides Sort (leaving Group in its island), the
keyboard shortcut sheet and command menu drop **Sort tasks** (S does nothing), and
the mobile drawer omits its Sort section. The list's column headers stop sorting:
Due date shows a plain label, and Updated keeps a static descending arrow whatever
the stored sort is. Clearing search brings back the stored sort and every control
unchanged. CRM task lists search by rerunning their own query, so their Task and
Updated headers keep sorting during a search. That query swaps a due or start
date sort for Updated, newest first, so the Due date header shows a plain label
while searching and Updated shows the descending arrow in place of a selected date
sort.
Boards group the loaded search results as before, without complete counts or grouped-search requests.

**Filter → Due date** offers Overdue, Today, Tomorrow, Next 7 days, Later,
Has due date, No due date, and Custom range. **Any due date** removes only the date
filter. Custom range includes both selected calendar dates; either endpoint can be
empty. Cancel leaves the previous filter unchanged. Status remains independent:
select Completed or Canceled explicitly to include closed tasks in a date filter.
The mobile controls use the same options and date-range dialog in the sliders drawer.

**Group → Due date** uses non-overlapping viewer-local calendar buckets, with No due date last:
Overdue is before today's midnight; Today and Tomorrow cover those entire days;
Next 7 days covers D+2 through D+7; Later starts at D+8; No due date includes
missing and cleared dates. Relative filters and groups refresh at local midnight,
timezone changes, and app resume. Changed boundaries start fresh continuation pages.
Task lists show an editable **Due date** property column with a calendar icon
only when a date is set; click its header to switch between Due soonest and Due
furthest away. Phones and narrow panes show only the urgency-colored icon for
dated tasks. Empty date cells remain editable without a calendar icon. The
dropdown shows the current date, or **No due date** when unset, above the date
choices. Due dates stay outside the title.
Board cards show due dates in property pills. Overdue dates
on open tasks use the danger color; only dates due today or tomorrow use the
warning color. On light themes, list and board warning icons and text mix 60%
warning with 40% foreground for contrast; dark themes keep the warning color.
Later dates, completed tasks, and canceled tasks have neutral due dates. Urgency
refreshes at local midnight, on timezone changes, and app resume.
Date selections persist with the navigation entry and round-trip through
`tasks.dueDate`, `tasks.dueStart`, and `tasks.dueEnd` URL parameters.

With `enable-task-start-date`, lists sort, filter, and group by Start date the
same way: **Starts soonest** and **Starts furthest away** sort (missing starts
last, never reversed); **Filter → Start date** offers Started, Today, Tomorrow,
Next 7 days, Later, Has start date, No start date, and Custom range, and combines
with the due-date filter; **Group → Start date** uses the same buckets, Started
being before today's midnight and No start date last. Both No due date and No
start date headers show the slashed calendar. The selections round-trip
through `tasks.startDate`, `tasks.startFrom`, and `tasks.startTo`, the entry
state, and saved task views (`startDate` in the definition). There is no Start
date column: the Due date column shows the range. Boards show Status columns
when grouped by Start date, as for the other list-only groupings, and the Gantt
does not move bars between Start date groups. With the flag off, the Start date
choices are hidden, and once the flag is known off (not while it loads) a stored
start grouping runs as the tab's default grouping, a start sort as Updated, and
a start filter not at all; the URL and saved view keep what they hold.

### Start dates

Behind `enable-task-start-date` (on in dev), tasks and projects have a Start Date
(system property `00000001-0000-0000-0000-000000000015`) beside Due Date. It is
optional: nothing is backfilled, and a task without one looks as it always has.

The task header and the project header show two pills, Start Date right before
Due Date. Both keep the calendar icon and a short muted word instead of a name:
`Start Nov 24, 2026` and `Due Nov 28, 2026`, or `Start` and `Due` alone when
empty. In the task header Start Date is a default title pill and pins with Due
Date: unpinning either removes both, and a title pinned before start dates (its
pins hold only the due date) shows the Start pill beside it. **Unlink** on a
date pill clears only its own date. The task composer and the new project
composer show the same two pills. The Properties panel (desktop and the phone
details) keeps Start Date directly above Due Date; an empty start reads **No
start date**. The list's Due date cell, the board card and a project's list row
still read as one range, `Nov 23 → Nov 27` (`Nov 23 →` with no due date, and one
date when both fall on the same day); overdue colours follow the due date only.

Every pill and row opens its own date's picker; the list cell, board card and
project row open the Due date picker. On touch each opens a sheet titled with the
property's name. The picker is a date menu: **Set start date…** / **Set due
date…**, the suggestions, **Pick a date…**, **Add time** and **Clear date**. A
suggestion shows the day it lands on only when its label doesn't already say it
(`In 2 days` — `Thu, Nov 26`; `Today` alone), and a typed date lists one row per
day (`fri` and `Friday` are one row). ↑/↓ and Ctrl+J/K move, Enter picks, Escape
closes, and Backspace in an empty search clears the date. **Pick a date…** shows
the shared calendar: this date filled, the span to the other date tinted. A pick
saves and closes. Start Date is never offered in Add property menus. With the
flag off nothing shows it, apart from a row already set (by an agent or the SDK),
which the Properties panel lists like any other property.

The rules between the dates: a start is kept at the start of its day. A start
on a day after the due date moves the due date with it, keeping the days between
(Nov 24 → Nov 28, then start Nov 30: due Dec 4). A due date on a day before the
start pulls the start back to that day. The other pill and row change at once,
with no notice. When a pick moves the start past the saved due date, the picker
saves the due date first, and when it pulls the start back, it saves the start
first, so the server's start rule never clamps either.

Times belong to each date (`has_time` on the stored value). **Add time** gives
this date the next full hour on its day; a due date on the day of a start with a
time gets the hour after the start, as an event's end does. The other date keeps
its own time, or stays a whole day. A date with a time opens to its clock times
instead (**Set start time…** / **Set due time…**; typed times such as `3p`
work); due times on a timed start's day show the length each gives in the
interface language (`1h`, `1h 30min` in English). A new start time moves a timed due date with it, keeping the length. Below the times, **Change day** (with the day it changes, `Thu, Nov 26`)
moves the date to another day at the same time, **Remove time** makes it a whole
day again, and **Clear date** clears it. A due date without a time on a timed
start's day is held at the end of that day. Times follow the calendar's
12/24-hour setting. Pills and Properties rows read a timed date as `Nov 26, 2pm`;
list cells, board cards and project rows write times compactly, as calendar
events do (`Nov 26, 2–4pm`), and across days show the days alone (`Nov 26 → Nov
28`); a range with one timed date reads the other as a day (`Nov 20 → Nov 30,
3pm`). A due date with a time is overdue from that moment. Agents set a time
with `date_has_time` on SetEntityProperty; the SDK with `tasks.create({ dueDate,
startDate, withTimes: true })` or `setProperty` with `has_time: true`.

A date without a time held at 00:00 UTC names that date for every viewer.
SetEntityProperty asks agents for midnight in the user's zone, and the SDK
sends `tasks.create({ dueDate: '2026-12-05' })` as `2026-12-05T00:00:00Z`.
With `enable-whole-day-dates` (on in dev and on a local stack), the server
applies the rule for the acting user and the task's owner: SetEntityProperty
stores a whole day at 00:00 UTC of the date as written, a Notion import stores
a bare date that way, applying a project template writes the project's and its
starter tasks' dates that way, and **Task is due** fires at 9:00 on that date. Without
the flag, whole days are read and written as before. Verify across zones with
`Emulation.setTimezoneOverride`.

Writers other than the picker (agents, the SDK, quick input, routines, the
board's deadline move) go through one server rule: the start never lands after
the due date. A start set after it is saved as the due date, a due date set
before the start moves the start to it, and neither write is refused.

With `enable-whole-day-dates`, the web app reads a date without a time held at
00:00 UTC as that local day, and writes every whole day there (pickers, quick
input, board moves, Gantt drags, task template defaults). Task and project lists send the
viewer's zone as `timeZone` on their Soup input, continuations included, so the
server's filters, sorts, date groups and project due filters compare a whole
day by the viewer's calendar day; the board's local sort and the cache's date
groups use the same zone. Date saves send the writer's zone with
`setEntityProperty`, so a timed start on a whole-day due date's day is kept.
Without the flag, dates are read, written and compared by instant as before.
To verify, use `Emulation.setTimezoneOverride` with zones west and east of
UTC: a whole day shows, sorts and groups as the same date in each.

A date arriving starts routines with **Task is due** or **Task starts**
(`task.due`, `task.starting`; see the Routines section of
[navigation](navigation.md#routines)): at its time, or at 9:00 on its day in the
task owner's zone without one. The server keeps the dates still ahead in
`task_date_firings` (`crates/projects/tasks/task_date_firings`), whoever wrote them, and
checks the task again when the moment comes.

Verify dates around midnight and a daylight-saving transition. Check both sort
directions with tied and undated tasks. Filter during local and service search,
then edit or clear a due date: loaded rows move between buckets immediately,
and refetches correct complete counts and previously absent tasks. Gantt's
saved-date semantics do not change.

## Time logged

Behind `enable-time-tracking`. A task's property row has a Time pill
(`InlineTaskTimeLogged` in `Notebook.tsx`, from `features/time-tracking`)
showing Time logged, the sum of the task's entries, or "Time" when nothing is
logged. It wears the row's other chips' look (`secondary`, `xs`, a
`size-3 touch:size-4` icon). On desktop it opens a popover: a length input that reads `1h 30m`,
`1.5h`, `90m`, `1:30` or a bare number of hours and shows what it understood
(Enter logs it for today), one-tap 15m/30m/1h/2h, Custom entry (length, day,
optional start and end, note) and the entries by day with day totals. An
entry reads like a Discussion comment (`EntryList`, the same rows in the
popover, the phone sheet and a My week cell): the person's picture and name,
quiet (muted, regular weight), then quieter still the start–end span and
"timer" when a timer made it (wrapped under the name when they do not fit
beside it, never cut), the length and the author's ⋯ menu on that line
(others' rows keep its space), and the note in full ink at the row's size
directly under the name, wrapped and cut to three lines with Show more. On
touch it opens a bottom sheet with the one-tap lengths, Custom entry and the
entries; tap one's own entry, or swipe it right, to edit it, left to delete it. Only
people with edit access log; everyone who can see the task sees its entries;
only an entry's author changes or deletes it. Time logged never shows as a
generic property row or details row, and the Add property picker never offers
it; with the flag off nothing about time shows. Typed entries save at once and wait offline in the durable
queue; the entry id is the replay key.

### Timer

One timer per person, stored on the server. Start timer is the first control of
the Time popover and sheet, and a row in the phone title menu; while the task
is timed each of them shows the live count and stops it. A desktop task's
header has no timer button. The running timer
shows in the desktop rail (a card with Stop and log, Open task, Discard) and
above the phone dock (`timer` float region; the name opens the task, the square
stops it), on every screen, and its count shows beside the task on its row,
board card and pill. Stopping saves an entry rounded to the nearest minute and
toasts "Logged 42m" with Edit; a timer stopped under half a minute saves
nothing (as a discard does) and toasts "Nothing logged: under 30s", and a
switch away from one drops it without a toast; starting on another task stops
and saves the first and toasts what it
saved with Undo (discard the new timer, restart the first from its original
start, planning the session that entry replaced again when the first timer was
started from one, then delete the entry it saved; if that delete fails, the
restarted timer is discarded and the restored session removed, so the entry
stays the one record). Edit and Undo close
their toast before they act, so it never covers the entry dialog or sheet. On a phone the Time sheet closes when its Start timer or Stop and log is pressed, as the title menu does, so the toast that follows takes the first tap. A timer past eight
hours is refused on stop, and on a start that would stop it: the dialog sets
when you stopped, logs all of it (up to 24 hours) or discards it, and a start
then goes on, its "Logged 9h on …" toast naming the task it stopped. Timer changes are refused offline, and one that gets no answer (the
request failed, so it may still have landed) re-reads the running timer before
the next press; the change is never resent. When the server shows it landed,
the app says nothing (no failure, and no saved-entry toast or Undo, since the
reply that held them is lost). Other sessions of the same person
re-read on the gateway's `time_tracking_changed`, and every session re-reads
when its live connection comes back.

Every surface counts from the timer's stored start, from its first paint: on
opening the task, after a reload, in a second tab or split, and when a hidden
tab shows again. The count corrects for the device's clock only with the
server's time in this page's own replies, timed from halfway through the
request, never with a copy the cache hands out again later (another tab's
reply, a re-read after the page was hidden), which would move the count back
by that copy's age, nor with a reply slower than ten seconds (its request
waited out a frozen page). Until the server has answered this page's read of
the running timer, a task's Start is disabled and the phone title menu leaves
its Start row out, since a cached copy can miss a timer started elsewhere;
Stop stays available. Before any copy is read, no count shows.

To test the over-limit dialog, start a timer through the API with `startedAt`
nine hours back (the start accepts any time in the last 24 hours), then stop it
in the app.

Verify on a local stack at desktop 1440 and phone 390 with touch, as an editor
and a view-only teammate (a task shared with the team at view level, its edit
link turned off): log each accepted form, a one-tap length and a custom entry
on another day; edit and delete one's own; the teammate sees entries and no
input; a log made offline lands once after reconnecting.

### Planned time

With `enable-calendar-tasks`, `enable-task-start-date` and `enable-time-tracking`
(all read by `useCalendarSessionsFlag`, as the calendar's blocks are; the server
refuses planning writes without time tracking), a person plans when they will work on a task: sessions of their own, each a start and an end
(`features/time-tracking`, over the shared planned-session queries and writes in
`queries/planned-sessions.ts` and `primitives/create-planned-sessions.ts`). **B**
on one task focused in a list, an open task, or a row of the calendar's Tasks
section opens **Plan time** (`openPlanTime`, `views/plan-time-dialog.tsx`), a
one-line command menu like email's Remind me: `tue 2pm 1h`, `fri 10am 90m` or
`tue 2-4pm` is read by the natural_time reader (`core/plan-phrase.ts`); a time
without a length plans one hour (marked "default length"), a guessed AM/PM
offers both readings, and a day alone (`tue`), a length alone (`30m`), a passed
span, more than 24 hours or more than a year ahead each say why instead. B does
nothing in a text field. The desktop Time popover's field reads **Log or plan
time…**: a length logs as before, anything else is read the same way and offers
**Plan …** rows (Enter takes the first). The viewer's planned sessions on the
task from the start of today (`taskPlannedSessions(from:)`, so the next one is
there however many older ones the task has) list above the logged entries, by
day and earliest first, each with a ⋯
menu (**Log it** once it has started, for whoever can edit the task, and
**Remove**). The pill reads `1h 40m · Fri
10am` with the next session that has not ended, `Fri 10am` beside a calendar mark
with only plans, and stays exactly `Time` with neither; an open panel keeps the
place it opened at when the pill's width changes, and moves with the pill when
the row's width changes (a resized window). On touch the Time sheet
adds a **Plan time…** row that opens a page in place (Back, the typed line and
its readings, Day, Start and Length fields, which show what the line reads as
until one is changed by hand, Cancel and Plan, off while the line can't be
planned until it reads again or a field changes); planned rows have the same ⋯
menu and swipe left to remove and right to log. A server that cannot answer the
planned-session read leaves the pill and panel as they are without plans; a
refused plan toasts. Writes trace as `time.session.plan` / `.remove` / `.log`
with `time.surface` (`calendar.keyboard` for B, `calendar.popover`, `task.time`).
With the flag off nothing about plans shows and no planned-session query runs.

A calendar due flag opens a **Due date** card (a sheet on touch), with the task
link, deadline, project and assignee. A task assigned to the viewer with edit
access offers the existing Start/Due picker, completion and **Plan time**; a task
assigned only to someone else is view-only. Planned-session cards use labeled
Day, Start, End and Duration rows, a primary timer action, secondary eligible Log,
and a separate **Remove planned session** trash button.

The calendar's Tasks section includes your open tasks with a due date or planned
time, plus ones you add with its **+** (the Tasks header on a phone opens the
picker sheet). Up to eight cached recent tasks appear before typing, in Quick
Access order, excluding listed and known closed tasks. Typing filters them at once
and lists the other open tasks the indexed name search finds below them, any
assignee, dated or not. Picking adds a task first without setting any time or date;
its membership and newest-first order survive reloads per user on this browser.
Added tasks precede dated tasks, which sort soonest due first. Adding keeps the
current Show more/Show less choice. Five rows show initially,
then **Show more**. Hover or focus an added undated, unplanned row to remove it from the list;
on touch the remove control stays visible. This never deletes or edits the task.
Saved membership is retained while a task is dated or completed: it appears once
in its saved position, disappears while completed, and returns if reopened.
Explicitly chosen tasks can remain unassigned; automatic dated rows stay assigned-to-me.

On desktop, dragging a task from the calendar's Tasks section onto a time opens
the slot popover with **Plan time** selected each time. Enter plans an hour;
left/right arrows choose **Due date** instead, which saves that date and time
and previews its flag in the all-day row. Any old due date is struck through.
An already planned task gets another session. A passed span opens on Due date
with Plan time disabled. Escape, Cancel, Close or a press outside before saving
changes nothing. Dropping on the all-day row or a day in Month immediately sets
a whole-day due date. These drops share `useCalendarSessionsFlag`; the existing
task date picker owns date adjustments and property saves, and `usePlanSpan`
owns planning refusals and writes. See the calendar walkthrough for the paths
and browser coverage.

### Time on a project

With `enable-time-tracking` on, desktop and tablet projects get a **Time** tab
after Overview and Tasks (`features/time-tracking/project-time.tsx`, mounted by
`views/project-workspace.tsx`; route section `time`). Its row holds the period
(This week, Last week, This month, Last month, This year; weeks start on the
calendar's Week starts on preference), Person / Task / Day, and Export CSV.
Below are three figures: the period's total ("Logged in November"), this
week's total whatever the period, and Tasks with time out of the project's
tasks the viewer can see. Rows open to what is underneath: a person to their
tasks, a task to its people, a day to its tasks; a task row (or a task's
Open task button) opens the task in the project's place, with the project in
its breadcrumb (on desktop and a tablet), or, with Shift or on a phone, as a
task in a split. Totals are summed on the server (`GraphqlUser.timeSummary`, which reads
the primary) and read again after the viewer logs time anywhere. Export
downloads the period's entries as the server's CSV (`GET /time/export`), and
says so when it left entries out. A project past the report's task
cap says its totals leave some tasks out. Phones keep the one-page project: a
Time row under Discussion opens a sheet with the period, its total, people
(each opening to their tasks) and the tasks with the most time; no export.
With the flag off there is no tab or row, and a `time` link shows Overview.

### Time in Tasks

With `enable-time-tracking` on, the Tasks sidebar has a **Time** section under
Projects with **My week** and **Team** (`tasks/time/week`, `tasks/time/team`;
`features/time-tracking/tasks-time.tsx`). The week starts on the calendar's
Week starts on preference, Saturday and Sunday hide with its Show weekends
off, and ‹ › step a week at a time with **This week** to come back; a week
outside this year is named with its year. Day columns read weekday first
(`Mon 23`), as in the calendar's week view. With
weekends hidden the week reads Monday to Friday, so every total, on desktop
and phone, counts only the days shown.

- Desktop **My week** is a timesheet: the viewer's tasks with time that week
  down the side, the days across, each task's total on the right and each
  day's at the bottom. Clicking a cell opens that task's entries for the day
  and a length field: Enter logs a new entry on that task and day (typing never
  overwrites the entries already there; edit or delete them from the list, as
  in a task's Time popover). A task the viewer can only view lists its
  entries without the length field. **Add task** puts a task on the sheet
  before it has time; **Start timer** asks for a task and starts the timer on
  it. A task name opens the task in the week's place
  (`tasks/time/week/task/<id>`); its breadcrumb reads My week and, like
  closing the task, returns to the week. Shift-click opens it in a new split,
  and a task already open in another split is brought forward there. Below
  about 830px the grid scrolls sideways rather than squeeze out the task
  names.
- **Team** is the same grid by person: every current member of the viewer's
  team, read-only, counting only tasks the viewer can see.
- Phones and tablets show **My week** as the week's days, each with its total
  and tasks; **Log time** asks for a task, then opens that task's Time sheet.
  Team lists each member opening to their days; a member with no time is a
  plain row with a dash. On a tablet a task tapped in My week opens in the
  preview pane beside the week, as in the Tasks list; on a phone it opens on
  its own.

The grid reads the primary and reads again after the viewer's own writes (and
their other sessions'), so a cell just typed shows its new total at once.

Every task a time view lists (a project's Time tab and phone sheet, desktop
My week, the phone and tablet My week) reads as its Tasks list row: priority
then status before the name, drawn by the list's own `TaskPropertyControl`
at the list's spacing, and the viewer's running timer after the name. They
only show the values, as a task's status does on the timeline: a press on
them opens the task like the rest of the row, and the task is where they
change. Editing them in place would need each task's permission, which the
server checks one task at a time, on reports of up to thousands of tasks.
They come from the summary's task (`TimeSummaryTaskFields`), the cached task
document the Tasks list also reads, so a status or priority changed
elsewhere shows on an open report. A task put on the sheet with Add task is
not in the summary until it has time, so its row reads that one task in the
same shape (`ReportTask`, through the same cached document) and shows them at
once, their place held while a task the cache lacks is read; when its first
time is logged the summary takes over and the row stays as it was.

## Import from Linear

Use **Import from Linear** in the Tasks tour/actions menu, or open
`/app/component/import-linear`, and choose a Linear CSV. The preview shows the
first 20 rows plus rows with warnings.

Each distinct assignee is matched by exact name or explicit email/identity using
complete contact evidence, not a suggestion page. Ambiguous or unmatched values
remain Unassigned with a warning. When lookup is unavailable, retry or explicitly
choose an assignee/Unassigned before importing. Manual choices override later
lookup results, including an explicit Unassigned choice.

The mapping button opens the shared single-user property picker. Search, or
scroll (PageDown on desktop) for later pages; choosing a person replaces the previous choice and retains
their name/email. Desktop uses inline controls; narrow screens stack them.

Clear or a new upload resets mappings. A late file read cannot replace a newer
file. Import snapshots assignments and locks editing while running. Account/session
replacement or closing the importer stops subsequent tasks; an already-dispatched
creation may still complete. Completed imports cannot be submitted again without
a new upload. Already-created tasks are kept; failed rows are counted, not
automatically retried.

## Saved views

Saved views are available on main Tasks, not inside Project or CRM task lists.

- Desktop and touch: saved task views appear directly below the built-in task views, with **Create view** as the final item. Saved project views follow the built-in project views inside **Projects**, also ending with **Create view**. There are no separate saved-view section headings or empty-state cards.
- **Create view** stays available while the list is empty, loading, or showing an error. Enter on the focused button starts a draft rather than opening a task.
- Every **Create view**, captured **Save view**, or **Duplicate** starts a fresh local draft at the end of its matching sidebar list, selected and marked **Draft**; no built-in view stays highlighted beside it. A project view's draft opens on the Projects list, including when started from an open project. Saving replaces the draft in place. Closing the naming dialog retains its name, sharing, and settings. Leaving a dirty new draft asks **Discard** or **Keep editing**; this includes switching lists/views, opening an item, and closing its pane or tab. A clean draft leaves without asking. Browser close/reload uses the browser's native warning.

With `enableEntityAppearance` enabled, owners can choose **Change icon** in a saved view's sidebar or header action menu. Desktop embeds the shared icon/color picker; touch opens its sheet. Pick an icon, change its color, choose an emoji, then Remove: every choice saves immediately and Remove preserves the color. Confirm sidebar and breadcrumb agree, including with unsaved filters. Disable the flag: saved appearance remains, but editing disappears and open pickers close. Another team member can see a shared view's appearance but cannot edit it.

- Desktop **Save view** and draft **Cancel** are separate standalone buttons with a gap, not segments of a button group.
- When filters, due date, layout, grouping, or sort differ from the built-in tab defaults, the filled **Save view** button appears immediately left of Filters on desktop and in an edge-to-edge mobile banner above the filter drawer footer. The borderless banner overlays content on a drawer-colored backing and has a leading bookmark icon on its button. Base settings and search alone do not show the banner. It captures current filters, relative due-date presets or custom calendar bounds, layout, grouping, and ordered sort directions, but excludes text search and scroll state. My Tasks adds **Me** to Assignee; Created by me adds it to Created by. Additional people in the same filter use OR matching.
- Saved views use the normal Assignee and Created by filters, not a separate Scope control. **Me** is relative for new selections; its tooltip says “Matches whoever opens this saved view.” An existing fixed-self Assignee filter also appears as the single **Me** row, without the relative tooltip, and keeps its stored identity. Other named people stay fixed. Removing Me clears both self aliases.
- Temporary filter, due-date, layout, grouping, or sort edits show a filled **Save changes** button and **Reset**. Opening or resetting a saved view restores all five, including due-date grouping and property sorts. Older definitions without a due-date filter remain unrestricted. Mobile still displays a list without replacing the stored desktop layout. On desktop, right-click a sidebar view or use its hover/focus **…** button for **Edit**, **Duplicate**, **Copy link**, and confirmed **Delete**. On touch, long-press the saved-view row to open these options in a sheet without selecting the view. On desktop, the selected view's topbar shows its saved icon and color before its name and an unframed ghost overflow button immediately after it. On touch, the sidebar sheet's rows carry those menus; creation and draft cancellation appear in the filter drawer's overlay banner above the footer; Save changes and Reset sit on the footer's right, opposite Clear all, not below the tabs. Non-owners cannot rename, share, overwrite, or delete a shared view.
- **Edit** opens the shared create/edit dialog with the saved name and team-sharing checkbox prefilled, without saving temporary filter, layout, grouping, or sort changes. Edit and delete dialog titles identify the saved view by name and wrap long names. Both create and edit modes use a 600px-wide dialog that stays within narrow viewports. **Duplicate** opens a private copy with a prefilled “(copy)” name and the original icon and color; duplicating the selected view includes its temporary settings. If the original has unsupported or invalid settings, the dialog warns that the copy omits them and leaves the original unchanged. Edit and Delete leave the current selection unchanged; Duplicate immediately selects its new draft.
- The optional **Share with team** checkbox shares only the view definition. Its adjacent info icon shows the explanation on hover; click, tap, or keyboard activation opens it without changing the checkbox. Each teammate still sees only permitted items. Both the owner and viewer must currently belong to that team; leaving disables access and rejoining restores it.
- Leaving an already-saved view or opening task detail discards its temporary edits without prompting. New, unsaved drafts use the leave confirmation instead. The return breadcrumb retains an existing saved-view identity and reloads its stored settings.
- Choosing a built-in task view leaves the saved view, clears its selection, and applies that built-in view's scope and filters without marking the saved view dirty. This also closes an open task detail. Back restores the saved view with its stored settings; temporary edits are not saved. Check each built-in task view from both a clean and edited saved view on desktop and touch.
- An unavailable or deleted view shows an explicit unavailable state, not All Tasks under the old name. Unsupported or malformed filters are skipped while supported filters apply immediately. A danger-colored banner above the results names affected filters or view settings without an extra description. If no filters apply, the list shows all permitted tasks, including closed tasks. Loading never changes the saved definition. Unknown tag/person labels retain their filters until deliberately removed. Ordinary **Save changes** is disabled until the app understands every setting or the owner explicitly removes unsupported settings; Edit remains available.
- Owners can choose **Remove & save** at the right edge of that banner. It removes only skipped settings from the stored definition, preserves supported filters, due date, layout, grouping, sort, and sharing, and leaves temporary edits unsaved. The banner disappears only after a confirmed save; failures retain it for retry, and revision conflicts offer **Reload saved view**.
- A conflicting save retains the draft and offers **Reload saved view** or **Duplicate**. A network failure also retains the name and sharing inputs.
- Copy links use the existing split search codec, for example `/app/component/tasks?s0.tasks.savedView=<uuid>`.

Verify creation without early persistence, explicit save/reset, copy versus owner-only editing, desktop/mobile metadata dialogs, and returning from task detail. Repeat with another teammate, a removed/rejoined owner, an unavailable tag, and a stale revision.

Exercise these flows at desktop, phone, and tablet widths. Verify the touch header controls reserve their full height without overlapping task content, including after scrolling and returning from a drawer. Check that the mobile creation banner stays above the footer while filters scroll behind it and that the final filter controls can scroll clear of the banner. Verify it appears for changes to filters, layout, grouping, or sort and disappears when all four match the built-in tab defaults. Check focus after opening and closing Edit, Duplicate, or Delete. These focused dialogs use the shared imperative dialog host and must close when their owning account or view changes. Saving from the filter drawer closes it before opening the name dialog; Cancel or Escape reopens the unchanged filter draft, while a confirmed creation selects the new view without reopening the drawer. Delay a save while navigating or editing filters, and delay a deletion while selecting its target: stale saves must not change the new selection, later filter edits must survive, and confirmed deletion must clear its selected target.
Also return a malformed definition from create or from another row's update: the selected view must remain accessible. Advance the selected view's revision while a duplicate saves; completion must not navigate away. Ordinary creation retains current facets even if its confirmed definition differs.
Verify mixed supported and invalid entries, unsupported fields, conflicting tag bindings, and an unknown version. Supported conditions must immediately filter results while the danger banner stays visible. If none apply, verify unfiltered tasks, including closed tasks. Confirm the saved definition is unchanged on load, reset, and navigation, and permission failures still show an unavailable state without querying tasks.
Verify banner cleanup on desktop and mobile, including an entirely unsupported definition. Confirm that only owners see the action, temporary filter edits stay unsaved, sharing stays unchanged, and failed or conflicting writes retain the original definition and warning.
Verify layout-only, grouping-only, and sort-only save/reset, duplicate and reload, sort direction, mobile list fallback without overwriting a saved board/Tree/Gantt layout, and delayed saves while presentation changes. Older views without grouping default to Priority. A future filter, layout, grouping, sort, or version must warn and block ordinary Save changes without altering the original; explicit cleanup remains available.

## Display menu and columns

Behind the PostHog `enable-task-columns` flag (on by default on a local stack
and in hosted dev; `just flagpig set enable-task-columns off` turns it off
locally), one **Display**
button replaces the **Task layout** group, **Sort** and **Group** in every task
list header: main Tasks, a project's Tasks tab, the CRM task lists and the
teammate pane. **Filter** stays its own button. With the flag off or still
loading, every control is as the other sections describe it.

- Desktop: **Display** opens a popover named **Display options**. Its layout
  tabs are List, Board and enabled Gantt; **Group by** and
  **Sort** are selects with the options the old buttons had (a board offers
  its own groupings). During a text search Sort is disabled and reads
  **Search order**. `s` opens the menu, also during a search. A pane too
  narrow for the header hides the Display button before New or Search.
- **Group by** and **Sort** fit their value and sit at the right of their
  row.
- **Show subtasks** is a switch below Sort, in the List layout only and only
  with the `enable-task-tree` flag. On, the list draws as the
  [tree](#tree-layout): nesting, carets, thread lines and drag to another
  parent. Off, it is the flat list. There is no Tree tab: List stays the
  chosen tab while the tree draws. The switch stores the layout as `tree` or
  `list`, so a Tree link or a saved Tree view opens with the switch on.
  Choosing Board or Gantt and then List gives the flat list. Space toggles the
  focused switch and the focus stays on it.
- **Columns** shows in the List layout only, with Show subtasks on or off:
  one wrapping set of small pills, filled while a column is shown and
  outlined while it is hidden. The pills keep one order, the built-in columns
  then the custom ones by name, so a press only fills or empties its pill and
  focus stays on it. The built-in columns are Due date, Project, Assignees,
  Updated and Created by; a host that hides Project or Assignees does not list
  it. Every custom task property follows. A column shown again goes last in
  the list. **Reset to default** sits in the menu's footer, below a divider
  that spans the menu. It is enabled once the columns differ from the default,
  and removes the stored layout.
- The layout tabs head the menu with no divider below them. Keyboard focus on
  a tab recolors its edge rather than drawing a ring; a click shows no focus
  cue. The Group by and Sort lists open one layer above the menu.
- Once the columns differ from the default, Created by and Assignees follow
  their width. Created by shows the avatar and name from 72px (136px when
  added) and the avatar alone below that; a cut-off name shows in full on
  hover. Assignees shows avatars and a first name or a count from 120px, and
  avatars alone below that. Each header shows its label or its icon to
  match. An unmodified list keeps Created by as the avatar at the row's end.
- The custom properties load when the menu first opens, not with the list.
- Desktop and tablet: drag the thin line at a column header's right edge to
  resize the column (Left and Right on the focused handle change it by 8px; a
  double-click gives the default width; Escape cancels a drag). The columns
  after it move with the edge. The title and the columns before it stay put,
  and the list scrolls sideways once the columns are wider than the pane.
  A press on a handle that doesn't move leaves every column in place. Each
  column has a least and a greatest width by what it shows (dates and
  numbers narrow, text and links wide; a custom property's by its type), and
  starts at that kind's default width (`TASK_COLUMN_WIDTHS` in
  `features/tasks-view/core/task-columns.ts`). Updated keeps 0.75rem after
  its text.
  The **Task** title has the same handle: dragging it moves every column,
  down to 192px. Until it is resized the title fills the room the columns
  leave, and a double-click on its handle makes it fill again. Its width is
  stored with the column widths (a `content` entry in the layout). A title
  with a width keeps at least 0.5rem after the last column.
  Scrolled sideways, the checkbox and title stay exactly in place over the
  columns, with one line and a soft shadow at the title's edge from the
  header down through every row. They fade in while the list is scrolled
  sideways and out back at the left edge (no fade with reduced motion).
  A column moved by its header (a drag, Alt+Left and Alt+Right, or the
  header menu's Move left and Move right) glides to its new place with the columns it passes, header and cells together;
  nothing glides for a person who prefers reduced motion.
- The layout is stored on the device for the signed-in person
  (`macro:tasks:columns:v1:<user id>` in local storage) and is shared by all
  their task lists; a saved view stores its own. Two task lists open at once
  do not sync until one is opened again.
- On desktop, in the List layout, drag the handle on a column header's edge
  to resize the column. Left and Right on the focused
  handle narrow or widen it by 8px, and a double-click gives back its
  default width. The first resize stores a layout.
- Drag a column's header to move the column. Alt+Left and Alt+Right move the
  focused header's column one place. The checkbox and **Task** title stay
  first.
- With a stored layout, a list too narrow for its columns scrolls sideways.
  The checkbox and title stay pinned at the left, on an opaque backdrop, and
  each header scrolls with its column.
- Right-click a column header, or press Shift+F10 or the menu key on a
  focused one, for its menu:
  - **Sort ascending** and **Sort descending**, for Task, Due date and
    Updated. The current sort is checked.
  - **Hide column**, for every column but Task.
  - **Move left** and **Move right**, disabled at the ends and for Task.
  - **Add column**: the hidden columns, custom properties too. The chosen one
    goes right after this column; from Task it goes first.

  A right-click never sorts, resizes or drags. Touch devices have no header
  menu: the Display sheet has the columns.
- Touch: **Display** sits beside **Filter** and opens a sheet with **Group by**
  and **Sort** as option lists, and no layout tabs. Tapping the chosen sort
  again reverses it, as in the drawer. The filter drawer then has
  no Sort or Group section. A tablet's sheet also has **Columns**; a phone's
  does not, because phone rows have no columns. The sheet has no **Show
  subtasks**: a touch device draws the flat list.

The functional browser test mounts the real controls and task list over
synthetic tasks, with the data source and HTTP replaced. Run from `apps/web`:
`just test-functional task-columns.spec.ts`.

## Tree layout

Choose **Tree** in the **Task layout** group, after **Board**, to nest each
subtask under its parent task. The same button is in a project's Tasks tab
and in the CRM task lists (Sales Tasks and a record's Tasks tab).
With `enable-task-columns` there is no Tree button or tab: turn on **Show
subtasks** in the List layout of the
[Display menu](#display-menu-and-columns). It draws the same tree and stores
the same `tree` layout.
Tree is the List layout with nesting: Filter, Sort, Group and search work as
they do in List. Selecting Tree persists in `tasks.layout` or
`projectTasks.layout`, and a saved view can store it.

Tree is desktop only, behind the PostHog `enable-task-tree` flag. The flag is
on in development builds; `VITE_ENABLE_TASK_TREE=true` (or `false`) overrides
it.

- Flag off or still loading: there is no Tree button and no Show subtasks
  switch. A Tree URL
  (`?s0.tasks.layout=tree`) or a saved Tree view shows List and keeps the
  stored layout, so enabling the flag restores Tree.
- Touch: there is no Tree control. A Tree link shows List and replaces the
  layout URL parameter, as for Board and Gantt. A saved view shows List and
  keeps its stored Tree layout.

What to check in Tree:

- **Nesting.** A subtask sits under its parent, one indent step for each
  level, with thread lines from the parent's Priority icon down to its
  subtasks' Priority icons. Nesting is inside each group: with **Group** set,
  a subtask nests only under a parent in the same group. Top-level tasks and the subtasks of one parent keep the sort order.
- **Spacing.** A task with subtasks reads selection checkbox, toggle,
  Priority, status icon, name. The toggle takes one indent step (28px): 24px
  and 4px to Priority. A top-level task without subtasks has no toggle and
  keeps no room for one: it starts where it does in List, one step left of a
  top-level task with subtasks, so their names do not line up. A subtask's
  Priority is one step right of its parent's, with or without subtasks of
  its own, so the subtasks of one parent line up. A subtask's toggle is in
  its last indent step, under its parent's Priority. The status icon and the
  name move with Priority. The checkbox stays in its column, and the Due
  date, Project, Assignees and Updated cells stay under the column headers,
  as in List.
- **Parent name.** A subtask whose parent is not a row of its group is a
  top-level row with no thread line. It shows its parent's name in a pill on
  the row. A subtask under its parent shows no pill.
- **Expand and collapse.** A task with subtasks has a caret, a round 24px
  ghost button named `Subtasks of <task>`, as large as the Priority control,
  in the indent step before Priority. Its container is opaque, the row's own color
  (the panel with the row's hover, focus or selected tint on top), so the
  thread lines under it do not show through. It shows only on the row under
  the pointer and on the row with the list's keyboard focus; a collapsed
  task's caret is hidden like any other. The checkbox stays in its column
  beside it. A toggle changes only which rows show: it sends no request and
  does not rebuild the other rows. Click the caret to hide or show the
  subtasks; the click does not open the task. With the row focused, **←**
  collapses it, and **→** or **L** expands it. **←** on a collapsed task, or
  on a task without subtasks, collapses its group. A collapsed task is collapsed in every group. It stays
  collapsed through Back and Forward, and expands again after a reload.
- **Add subtask.** Right-click a task and choose **Add subtask**. The task
  expands and the task composer opens with that task as Parent task. The item
  is in every menu of a single task, in every layout; the **Add subtask**
  paragraph under [Task status icons](#task-status-icons) says where.
- **Drag.** Drag a task to give it another parent. The row under the pointer
  and the indent column under the pointer pick the place. The first column is
  where the Priority of a top-level task with subtasks is, after its toggle,
  and each level's column is one step further. Right of the row's own column, a subtask of that row's task; in the row's column, a task
  beside it, under the same parent; one column left for each level further
  out; in the first column, a top-level task. That drop clears **Parent
  task**. A drop changes only the parent. The sort order decides where the
  task sits among its new siblings.
- **Drop line and ghost.** While the drag is in the list, a faded copy of the
  task (the ghost) shows right under the row the pointer is on, at the
  task's new depth, with a vertical accent line at its left. It shows after
  the rows there that are deeper than it, so the list still reads as a tree.
  The ghost follows the pointer, not the sort order: the task takes its
  sorted place only after the drop. The subtasks
  that show under the task move with it: the ghost shows them under it, as
  deep under the ghost as they are under the task, and the line runs down
  the task and all of them at the task's new depth. While the drop would
  change nothing, there is no ghost and the gray line runs down the dragged
  task's own rows instead. That is so on the task's own row and on its
  subtasks' rows, right of the task's own column. The pointer can be on the
  ghost, a group header or the space under the rows: the last task row it
  was on still counts. A drop outside the list, or **Esc**, moves nothing.
- **Motion.** A ghost glides from one place to the next when the pointer
  picks another place, and its content and line slide sideways when only the
  depth changes. A top-level task that gets its first subtask slides its
  content one step right, to make room for its toggle, as soon as the ghost
  shows under it. One that loses its last subtask slides back after the drop.
  The list shows a new place at once. Only while the pointer races down or up
  the list, at 15 rows a second or more, does it keep the place it shows, so
  no row moves; it shows the pointer's place when the pointer slows, or 50ms
  after its last fast move. A pointer must be a quarter column past the border
  between two indent columns before the depth changes. A release does not
  wait: the drop is where the pointer is, even when the ghost is still
  elsewhere. After a drop the ghost stays until the list shows the task
  under its new parent. The task's rows then start where the ghost was and
  glide to where the sort order puts them, and the rows around them glide to
  their new places. A glide takes 80ms and changes only a transform. A move
  during a glide leaves a row alone that is still on its way to the same
  place, and starts a row whose place changed again from where it shows. A gliding
  row has the panel's background, so a row it passes does not show through
  it. Nothing glides for a person whose system asks for reduced motion.
- **What moves.** The new parent expands at the drop. A drag from a selection
  moves every selected task; a selected subtask of a selected task stays
  under it. A drag with **Alt** held moves nothing and shows no line.

Limits:

- The tree shows only the tasks that match the filters. It does not load a
  filtered-out parent or subtask to complete a branch.
- A parent shows the subtasks that its group has loaded so far. More can
  appear under it when the group loads more tasks.
- A subtask whose parent is filtered out, or in another group, sits at the
  top level with its parent's name.
- A subtask that sits at the top level with its parent's name keeps that
  parent when it is dropped on its own row. Drop it in the first column of
  another row to clear its parent.
- A task's ghost shows under the pointer, also in another group than the
  task's own. After the drop the task shows in its own group.
- The ghost takes a row for the task and one for each row under it, so the
  rows after it move down. The row the pointer is on is before the ghost and
  stays where it is.
- A ghost that is less deep than the row the pointer is on shows after the
  rows under that row, which can be some rows down from the pointer.
- Only task rows glide. A group header moves at once, and so does a row that
  was outside the part of the list that is drawn.
- The drop reads a task's parents from the loaded tasks only. When a task
  between the dragged task and the new parent is filtered out or not loaded,
  the drag can make the task a subtask of its own subtask and store a loop.
  Each task in a loop then shows as a top-level row.
- A CRM record's Tasks tab nests rows and has carets, but takes no drop.

The functional browser test mounts the real layout switcher and task list
over five synthetic tasks, with the data source and HTTP replaced. Run from
`apps/web`: `just test-functional task-tree.spec.ts`.

## Gantt layout

Choose **Gantt** in the **Task layout** group to see task timelines.
The same option is available in a project's Tasks section. The timeline uses
Created at as the start and Due date as the end. With `enable-task-start-date`,
a bar starts at the task's Start Date, or at Created at for a task without one,
and a task whose dates have times draws at those times, with the hours zoom
available. Bars without a due date fade to transparent at the right edge.
The fade affects only the bar fill; labels remain visible.
Their displayed tail is a visual placeholder, not a saved deadline. A task or
project without a Start Date that was due before it was created (before the day
it was created, for a due date without a time) starts at its due date, as if
created then: a one-day bar on that day, or, with start dates on, a short mark
at a due date's time, with no hint. Invalid dates, and a Start Date after the
due date, are identified rather than silently displayed as valid intervals.
The calendar fills the available pane width and height, including empty space
below loaded rows. Zooming, pane resizing, and loading earlier items preserve the
visible calendar position. On first load, the chart centers on today after its
viewport is measurable. Refetches and later resizes do not reset the scroll.
Bars use the app's neutral depth-two surface without an outline, with a small
status-colored indicator. In light mode, bars have a stronger solid neutral fill,
and item panels have a subtle neutral fill and clearer border.
Dark-mode base surfaces stay unchanged. Active items due within seven calendar
days use a danger-color background gradient at the due-date edge, blending into
the neutral fill toward the left and strengthening as the deadline approaches.
Due-today and overdue items use the strongest tint; completed, canceled, and
undated items stay neutral.
Deadline tints and the Today marker refresh at local midnight and when a tab
becomes visible or focused again.
The tint only appears when the actual end is inside the calendar range.
Bar text stays inside the visible portion of its bar as you scroll, zoom, or
open the item drawer. A bar too short for its name shows the name beside it,
to its right, in muted text, until zooming in makes room.
The full-width date header stays visible during vertical scrolling; the pointer's
date label stays in that header, and the vertical scrollbar begins below it.
Timeline-edge fades stay within the date header, beneath its floating buttons.
Fades start at the calendar edges, span up to 128px, and shrink in narrow calendars.
The floating item list uses separate rounded, bordered, low-contrast panels for
consecutive groups. Items clip inside their panels and use the same height and
padding as bars, with transparent backgrounds and hover-only highlighting.
Group headers match the normal list's rounded surfaces, status tints, disclosure
controls, and count pills.
The list starts expanded in wide panes and collapses automatically below 640px
until you explicitly choose open or closed. That choice stays in effect across
pane resizes while the chart is mounted. Use the top-left toggle to change it.
The drawer slides in and out, respecting reduced motion, and shares vertical
scrolling with the bars without shifting dates or reserving calendar width.
Clicking or focusing the calendar keeps the list open.
Escape or the toggle closes it; focus returns to the toggle when closing a focused
item. Closed drawer items are not focusable.
Task and project context menus remain available on drawer items. **Today** and
timeline settings are separate floating buttons at the top right.
Hold **Ctrl** or **Cmd** and scroll to zoom between 4 and 80 pixels per day, keeping the date
under the pointer in place. Hold the middle mouse button and drag to pan both axes,
including from bars or item panels, without changing dates or grouping properties.
Release the button, press Escape, or move focus away from the window to stop panning.
Ordinary scrolling is unchanged. Period presets in the settings menu also set zoom;
calendar labels adapt to the zoom level.
Floating controls at the chart's bottom right zoom out/in around the visible
calendar's center. The percentage/reset button stays visible; adjacent minus/plus
buttons sit to its left and appear on hover, keyboard focus, or during Ctrl/Cmd scroll zoom.
Minus/plus controls have no invisible hit area while auto-hidden; when revealed,
they remain visible but disabled at zoom limits or during edits.
The reset/value button matches the zoom buttons' height and has a fixed width
for the full percentage range. Click it to reset to 100%; the same zoom limits apply.
Controls stay fixed during scrolling and are disabled during date drags.

**Today** smoothly centers the current day, except when reduced motion is enabled;
initial centering is immediate. Its line extends into the calendar header, stays
behind bars, and clips outside the left item panels, including their gaps and
rounded corners, until the drawer finishes sliding closed. Only items and bars
have hover feedback, not full calendar rows.
The settings menu
changes the displayed period (Day, Week, Month), toggles calendar lines, and
changes their spacing (Daily, Weekly, Monthly) and
style (Solid, Dashed). Grid settings do not change item dates. Compact bold month
names share the main date band and switch from abbreviated names at Month zoom
to full names at Week/Day zoom. The pinned month always includes its year; other
months show the year after January only, when a new year starts. Unpinned month
text is centered on its date mark; a trailing year does not shift that center.
Short, higher-contrast date marks stay anchored to their calendar dates, even
when month text hides an overlapping day number. Marks do not move with the sticky month
labels, so daily gaps stay equal across month boundaries. Month/year labels fade
as the next month pushes them toward the left edge, before the expand/collapse
button.
Week-scale date marks divide each month into four near-even calendar-day sections,
not Monday-based weeks. Weekly grid lines use the same sections. Day spacing and
month widths still follow the real calendar, including leap-year February.
Labels remain visible during horizontal scrolling,
and the date header remains visible during vertical scrolling. The calendar
extends as you approach either horizontal edge, even during continuous scrolling.
Left-edge rebasing preserves the current visible date immediately; right-edge
extension does not write the scroll position. Click a task label or bar to open
the task; right-click either for the same actions as its list item.

Timeline dates are read-only with the start-date flag off: bars have no resize
handles or end-date editing, Created at stays fixed, and moving a bar between
groups does not shift its dates. With the flag on, a bar with a due date can be
dragged across to move both dates, or by either edge to move one; a drag that
starts mostly up or down still moves it to another group. Only the ends that
moved are saved, the due date first when the new start passes the saved one. A
task or project without a Start Date gains one only when its start edge moves,
or, for a bar drawn from its due date, when its due date moves, so its start
stays where it was drawn. Whole days move by days; a bar with times moves by
the zoom's step (days at week and month zoom), keeping each end's time of day,
and an end saved without a time stays a whole day.

When grouped by Status, Priority, Assignee, or Project, drag a task's list item or
bar into another visible group to change that property. Projects support Status,
Priority, and Assignee moves. Move at least 10px to start a drag; ordinary clicks
still open items. The drag overlay snapshots the visible item or bar; the original
placement dims, and a dashed ghost reserves the destination's sorted row. Drag
sources stay mounted during virtual scrolling and immutable row updates.
If the item already belongs to the destination assignee group, its existing row
becomes the ghost instead of creating a duplicate. Drop on a group's header
(including collapsed groups) or its rows. The active sort determines the resulting order; same-group reordering is
not supported. Assignee moves replace only the source assignee and preserve other
assignments. Unassigned accepts only a sole-assignee item; mixed-assignee drops
are rejected so they cannot clear other assignments. Creation-date grouping
and ungrouped views do not accept group moves. Membership and destination checks
run again on release. Escape cancels, failed saves show an error, and neither
Created at nor Due date changes during a group move. Active filters still apply.
Task group moves follow the task list's editing policy: no task or destination
permission prefetch is required before attempting a save. The backend authorizes
property writes; rejected saves roll back, show an error, and release the task lock.
Project Gantt also shows empty Status/Priority destinations from property options,
Unassigned when allowed, and assignees already seen in the current collection
scope. An emptied assignee group remains available for another drop. The ordinary
project list still shows only its loaded groups.

Drag horizontally across empty calendar space to open the task composer with
Due date prefilled and visible. Past dates and permission-disabled creation remain
unavailable, without a diagonal-line pattern.
This works with no loaded rows too. Release opens the composer rather than
immediately creating a task; Escape cancels the selection.
In a project's Tasks section, creation preserves that project and its edit gate.
The Projects collection offers the same interaction with the project composer.
The selection sets only Due date, not Start Date; Created at remains automatic. New selections begin today or later, so creation never produces
an end before Created at. Existing overdue items remain unchanged.

The timeline reuses the list's filtered, sorted, grouped rows and collapsed
state. Sidebar items fill the list's inset width and share vertical scrolling with
bars. Compact group headers show the grouping's icon and span both the list and
calendar; they remain visible when the list is collapsed.
A continuation row loads the next page when it scrolls near the visible rows,
showing a spinner in the item list and at the visible calendar's left edge
outside the open list, even after horizontal panning. A failed page shows
**Retry loading tasks** there instead. Group continuations stay after their
group; the global continuation appears once after the loaded rows. As in the
list, a page that lands above the visible rows keeps them in place. Continuation
rows and group headers do not start range creation.
The chart contains loaded results, not an implied complete schedule. Selecting
Gantt persists in `tasks.layout` or `projectTasks.layout`, just like List and Board.

## Board layout

Choose **Board** in the **Task layout** group in the toolbar
(or **List** to switch back). One icon is selected at a time; hover or focus shows
its label. **Group by** offers Status, Priority, Assignee, Due date,
and (when Projects is enabled) Project.
Both layouts share one grouping, which restores with the Tasks navigation entry.
List-only None and Date groupings display Status columns in Board; switching
back to List retains those selections and collapsed groups until grouping changes.

Status, Priority, Assignee, Project, and Due date column headers have an icon-only
**Add task** plus button. The button opens the task composer with that column's
property preselected, while preserving the originating pane's other creation
presets. Due-date columns prefill yesterday for Overdue, today or tomorrow for
their named columns, D+2 for Next 7 days, and D+8 for Later. No due date clears any
inherited date preset. The draft's due date remains editable. **Unassigned**
and **No priority** start with that property empty. **No project** starts empty
outside project boards; project boards always retain the current project.
**No status** starts with **Not started**, because new tasks require a status.
Each pane or project scope and column keeps a separate composer draft. Dated
column drafts are also scoped to the current local day and timezone, so reopening
after midnight or a timezone change starts with the new date preset. Undated and
non-date columns keep their existing draft scope. Normal draft expiration still
applies. Project boards hide creation actions when the project is read-only.

Click a card's body or title to open the task. Right-click a card, or press
Shift+F10 on its focused title, for the List row's task menu; it acts on that
card alone, since the board has no selection. Right presses never start or
redirect a drag. Move at least 10 pixels with the primary
mouse button held to start dragging to another column; holding still does not
start a drag. Property pills remain interactive and do not start a drag.
A new destination column highlights once movement slows
or pauses for about 100 ms. Fast travel suppresses activation of new columns.
A valid hover shows **Board sorted by Updated**, **Created**, **Viewed**,
**Status**, **Priority**, or the active due-date sort label; during a text search it
shows **Move here**. The drop does not choose a pointer insertion slot:
its card takes its place in the current sort (or existing text-search order).
Same-column moves and column reordering remain disabled.
Layout, primary sort, sort direction, and grouping are reflected in `tasks.layout`,
`tasks.sort`, `tasks.sortReversed`, and `tasks.groupBy` search parameters.
Explicit URL values override saved preferences; back/forward navigation
restores the corresponding controls, including the layout.
Columns are 21rem wide, so they follow the text size (336px at the default 16px).
Each column loads its next page when the end of its cards
scrolls into view; a failed page shows **Retry** at the bottom of that column.
Ungrouped results, such as a search, load their next page from the end of any
column.
Use the horizontal scrollbar to reach more columns. Vertical wheel input over
empty board background or gaps also scrolls horizontally. A wheel gesture stays
with its original scroll area until momentum stops, even if another column moves
under the pointer. A new gesture inside an overflowing column scrolls vertically.
Each column has its own vertical scrollbar when its cards overflow, while keeping
its heading visible. Lane scrollbars appear while hovering the lane or scroll track
and hide 200 ms after leaving. Off-hover momentum does not reveal them; focus and
active scrollbar dragging retain visibility.
Normal columns fit their content up to the viewport height; only the hidden-column
summary fills the height. Both columns and cards are virtualized, so offscreen
content is not all present in the DOM. A column's vertical position restores when
scrolling away and back. The active drag source
stays mounted while scrolling to a destination.
While dragging, hold the card near a column's top or bottom edge to scroll its
cards vertically. Hold near the board's left or right edge to scroll horizontally;
moving beyond that edge keeps scrolling until release or cancellation. Valid drops
still require the pointer to be inside a visible destination column.

Column titles use status/priority icons, assignee avatars, or the project icon.
Active filters also restrict columns: excluded values do not remain as empty
boards. Allowed Status and Priority values retain empty destinations. Assignee
and Project columns come from matching task groups; there is no extra-column
selector. When filters hide known columns, a full-height dashed summary appears
at the end. A filter illustration, count, and outline **Reveal hidden columns**
button stay near the top of that column.
Status and Priority show **N hidden**. Assignee and Project show **N+ hidden**:
these lower bounds count known groups, not every group excluded by server filters.
**Reveal hidden columns** clears only the current grouping's filter;
other filters, the current tab, and search stay active. The dashed column is not
a drop target.

An icon-only status pill appears before the task title, and an icon-only assignee
pill appears to its right in every grouping. The lower row omits status, assignee,
and the grouping property, except that the exact due-date pill stays visible in
Due date grouping. The remaining properties use standard pill controls and icons.
Priority uses a compact icon-only pill; due date and project appear when set.
Metadata properties stay read-only, and pending writes disable editing.
A task assigned to multiple people appears in each person's column. Moving it
from Alice to Bob replaces Alice while keeping the other assignees. Moving to
**Unassigned** clears all assignees. Project moves change the task's Project
property (an initiative), never its legacy folder.

Task moves and property pills follow the list's editing policy without permission
prefetches. Property definitions and valid destinations must still be available.
A pending move disables further moves of the same task in every column;
failed writes use the shared property mutation's rollback and show an error.
A valid destination highlights and shows the sort overlay only while dragging
inside that column, not in gaps or outside the board. Drops move the card
immediately while the save is pending; failures restore its prior membership.
After a successful save, the board scrolls only as needed to reveal the destination
card, including virtualized columns and rows; already visible cards stay in place.
It does not scroll after a cancelled or failed drop, or when the current board
scope changes during the save. Successful moves show no notification.
A cross-column drop settles one opaque visual copy from the card's release position
into its sorted destination; the real card appears when the copy lands. The release
snapshot survives source unmounting after edge scrolling. Sorting updates retarget
an in-flight copy without restarting from the source column.
Visible placements animate during moves and rollback without animating ordinary
scrolling or paging. In Assignee grouping, moving to an already assigned person
reveals the existing card rather than creating a duplicate.
Reduced-motion preferences disable these transitions.
Filters remain active: completing a task or removing yourself as assignee can
hide the card from the current view. Click its title to open the task; modified
clicks can open a separate split.

Due-date drops reschedule the task: Today and Tomorrow assign those dates;
No due date clears the value. Overdue, Next 7 days, and Later open a date picker
restricted to that bucket, with explicit Apply and Cancel. The source placement
stays unchanged until Apply; Cancel, Escape, dismissal, or a scope change makes no
write. A failed save restores the prior placement and counts. Existing property
permissions and pending states apply, and the destination uses the active sort.
A due-date filter also hides buckets that cannot contain a matching date;
**Reveal hidden columns** removes only that date filter.
Priority and Status use the same sort choices as the task list.
The shared board primitives remain independent of Tasks queries and mutations.

## Cached grouped lists

Project grouping in the task list matches the Project column: tasks group by
their initiative Project property, with unassigned tasks under **No Project**.
Legacy folder membership does not affect these groups. Projects sort by name with
**No Project** last. Headers show the name the server labels the group with; a
group still labeled by its key resolves the name through the same authorized
identity query as the Project column. Verify two
projects and an unassigned task on desktop and mobile; changing or clearing a
task’s Project must move it to the matching group without reloading.

With GraphQL caching enabled, previously loaded grouped task lists remain usable
when their background refresh fails without an HTTP response. Load a Priority-grouped
view online, navigate away, then reopen it offline. Repeat by holding its GroupSoup
request: cached rows should appear before the response, and rejecting that request
must not replace them with **Tasks couldn’t be loaded**. A cached empty result is
also usable. An initial cache miss still shows failure; HTTP and GraphQL errors
remain visible even with cached rows. Change filters while retaining prior rows:
those older results must not hide a failure for the new, uncached query.

For project labels, warm the Projects list or a project detail, then scroll tasks
referencing that project out of view and back. With GraphQL caching enabled,
row remounts must reuse complete cached identities without new
`InitiativeIdentity` requests; missing identity fields still fetch. Explicit
permission refreshes remain separate. Hold a cold folder-preview or identity
request while scrolling on desktop and phone: only the row metadata may show
loading, and the list must remain mounted at the same scroll position.
After a project read is denied, scroll its row out of view and back: the cached
label must remain hidden until a new authorized response succeeds. Switch viewers
while retaining cached rows: mismatched identities must reauthorize immediately,
without exposing the previous viewer's data or repeatedly retrying a failed read.

## Reviews view

With `enable-tasks-reviews` enabled (on by default in development),
`Reviews` is available in desktop navigation and the mobile bottom dock's
`More views` drawer (or directly in the dock after Customize dock), not the mobile Tasks tabs.
It opens a separate `/app/reviews` shell. On wide touch its list stays beside the preview and Show sidebar opens navigation in a sheet; its desktop sidebar lists `Pull requests`,
`Authored by me`, `Assigned to me`, `Involves me`, and `Review requests`;
`Involves me` is selected by default. The selected tab is stored in the URL and
survives opening a PR and returning through the breadcrumb.
The top of the Reviews list (List layout) holds the GitHub `TutorialRow` (from `features/video-tutorials`) once that video is in its catalog. Enter on it plays or dismisses the tutorial instead of opening the highlighted pull request; any other button or link beside the pull request rows (the header’s filters, layout and search) also does what a click does, a button inside a pull request row that a click left focused (its checkbox, a link chip) still leaves Enter to the list, and the arrow keys bring the keyboard back into the list (the list controller's `element` option).
The list contains accessible GitHub pull requests of any status. `Involves me`
uses the server's participant filter for your linked GitHub account: author,
requested reviewer, assignee, commenter, or reviewer. Participant IDs are retained
across partial GitHub refreshes, so this is not strictly a list of current
review requests.
`Authored by me`, `Assigned to me`, and `Review requests` match the linked
GitHub user ID. If the link-status endpoint has no identity, the list explains
why the tab is unavailable.
On touch the sidebar offers **Search reviews** above its navigation. On desktop the
**List**/**Board** icon group lives in the header; List is the default and the
choice is remembered. The desktop header always offers an expandable Search icon; Command-F expands and
focuses it. The single row contains the selected scope, status tabs, grouped
filter and sort controls, New, and Search. Active-filter counts sit beside the
filter icon inside its button. A separate
**Open** / **Closed** / **All** toggle with icons (`aria-label="Pull request
status"`) picks the status in the desktop header and above the list on touch
devices, and the board hides it. The desktop sidebar has no layout or status
switches. Status tabs size to their labels with even horizontal padding and use
the shared fully rounded segmented style. When the header's actions would run
past it, the status tabs show only their icons (named by tooltip), then the
scope name hides; each comes back once the header has room. Opening the search
can take the tab labels when the field would not fit beside them. Check a 640px
window and 860px beside the docked sidebar, with search closed and open. Open
is the default; Closed includes both closed and merged PRs, and All shows every
status. The filter dropdown and mobile drawer also
offer independent Open, Closed, and Merged selections. Custom multi-status
selections hide the toggle, except the combined Closed preset keeps it visible.
A partial Closed-only or Merged-only selection leaves every option unhighlighted.
Status combines with other filters, counts toward filter badges, and applies
before pagination. Clearing filters resets to Open. Other filters cover
priority, linked work, started from, repository, author, assignee, label, and,
when a GitHub identity is linked, reviews (Reviewed by you, Not reviewed by you,
and Awaiting review from you). The selected scope remains in the desktop header
when the sidebar is collapsed; there is no separate title or search row.
Saved review selections stay inactive, including their filter badge and empty-state
copy, while the GitHub identity is unavailable; they resume when it returns.
Sort offers Priority, Recently updated, Least recently updated, Newest, and Oldest;
Priority orders the loaded rows most urgent first and keeps recency within a
priority. Date sorts group rows under the same headings as email (Today,
Yesterday, Last 7 days, Earlier this month, Last month, Older) by the sorted
date; Priority sorts and searches list rows flat. When visible PRs have GitHub
labels, a **Labels** section below Favorites lists them with a colored dot and
the name. These are GitHub labels, not Macro tags. Choosing a label shows only
PRs with it, and choosing it again clears it. Above it, an **Agents** section
lists the tools the loaded PRs were started from (Claude, Codex, Cursor, and so
on, with their marks); choosing one shows only PRs started from it, using the same
**Started from** filter as the filter menu. PR rows use the shared entity layout with selection checkboxes,
author avatars and names, and a context menu. The current user's Macro display
name appears when their linked GitHub identity matches the PR author; other
authors fall back to GitHub names. The virtualized list fetches more pages as
you scroll, including when local filtering removes most fetched rows.
Linked agent sessions appear alongside the row's other metadata pills and beneath
the PR detail title. Narrow PR rows put wrapping metadata below the title, keeping
session chips visible without squeezing the title. One session shows its name with the agent sparkle icon;
multiple sessions show a count chip that opens a list of names. Selecting a name
opens that session; Shift-click on the single-session chip opens another split.
Chip clicks do not open or select the containing PR row. Empty results have no
chip, and loading, private, deleted, or unavailable sessions never offer navigation.
The PR's status pill stays passive; status filtering lives in the Reviews list tabs.

Each PR row shows what it links to. A priority icon before the title comes from
the most urgent open linked task (a closed task counts only when none is open),
otherwise from a GitHub priority label (`P0`–`P3`, `priority: high`, `urgent`,
`critical`); the tooltip names its source. Row pills use the email tag style
(neutral outline; GitHub labels show a colored dot and name). After the title
they show where the PR was started, the **channel messages** its agents were
started from (for example an @mention), **Customer**s (CRM companies in linked
tasks' Companies property, or a company whose thread started a session),
**Ticket**s (tasks the PR text, branch, or comments mention as `MACRO-<id>`, and
tasks whose thread started a session), the GitHub labels, the author, the diff
size, comments, and the linked agent sessions chip. A channel pill names the
channel; hovering it previews the starting message in the same card as message
mentions, and clicking opens the channel at that message (Shift-click for
another split). Several channel messages stack as overlapping pills that spread
out on hover. Customer and ticket pills with one item open it; with more they
show `+N` and open a list. Items the viewer cannot access are omitted. When the
pills would squeeze the title, they drop their text (keeping icons, dots, and
tooltips) and overlap; they expand again once the row is wide enough. Rows show
a pulsing placeholder while links load. The first pill names where the PR was started
(Claude, Codex, Cursor, Devin, Copilot, Jules, or Macro), including PRs opened
outside Macro: a Macro agent session that opened the PR wins and shows the tool
its harness ran; otherwise a session link in the description (`claude.ai/code/…`,
`chatgpt.com/codex/tasks/…`, `cursor.com/agents…`, `app.devin.ai/sessions/…`,
`jules.google.com/…`, `macro.com/app/agent/…`), then footers such as
"Generated with Claude Code" or a `Co-Authored-By: Claude` trailer, then the
bot author (for example `Copilot` or `devin-ai-integration[bot]`), then the
branch prefix (`claude/`, `codex/`, `cursor/`, `devin/`, `copilot/`, `jules-`).
Its tooltip names the signal; clicking it opens the Macro session in a split or
the external session in a new tab. Filters add **Priority** (including No
priority), **Linked to** (an agent session, a ticket, a customer, a channel),
and **Started from** (each tool, or Unknown); these run on the loaded rows,
which wait for their links before matching. The PR side panel's **Linked work**
section shows the same origin under **Started from**, plus the priority,
tickets, customers, and channels.

**Board** lays the scope's open and merged PRs (status filter and tabs give
way to the board) out in columns: **Draft**, **In review** (checks running or
none), **Checks failing**, **Conflicts** (GitHub reports the branch conflicting
with its base; read live for the open PRs on the board), **Ready to merge**
(every check passed), and **Merged**. Cards show the status icon, priority,
title, checks, `owner/repo#N`, author, link pills, labels, and agent sessions;
clicking a card opens the PR. Right-clicking a card, or Shift+F10 on its focused
title, opens the list row's context menu. Dragging asks GitHub for the change as you: drop
on **Merged** (from In review or Ready to merge) to merge after the same
confirmation as the PR's Merge button; drop on **Draft** to convert any open PR
to a draft; drop a draft on **In review** to mark it ready for review. Checks
failing, Conflicts, and Ready to merge take no drops, and merged cards cannot be
dragged. A refusal shows GitHub's message and the card returns. **Load more pull
requests** fetches the next page.

Pull requests can no longer be favorited. PRs favorited earlier still appear in
a collapsible Favorites section below the views (hidden when there are none).
Favorite rows open the PR in Reviews (Shift-click opens another split), and their
context menu can remove the favorite. PR favorites also open in Reviews from the
global Favorites sidebar or command menu. A PR row's context menu offers **Open
in new split**, **Copy Link**, and **Open on GitHub**.

Select a PR to open `/app/reviews/pr/<foreignEntityId>` in the Reviews shell.
Opening a PR refreshes it from GitHub in the background for viewers with a
linked GitHub account, so labels, reviewers, and review state catch up without
waiting for GitHub's next webhook. A successful refresh also reloads the Changes
summary, so new commits replace the previous diff range.
Its breadcrumb returns to the Reviews list. Old `/app/pr/<id>` links redirect
to the Reviews detail. When the flag is off, the Reviews shortcut is hidden and
opening `/app/reviews` redirects to `/app/tasks` after flags load. Copied PR
detail links still work; check both URLs with the flag off.

The PR header has a **Changes** toggle (`aria-pressed`) with the diff's `+N −M`
at the PR's current base and head. It opens the same resizable Changes pane as
an agent session (see "Reviewing a linked GitHub pull request" in
[AI chat](ai-chat.md)) beside the PR, read-only: there is no review-note gutter,
notes chip, or hand-off card. The PR's split stores the pane in
`s<N>.changes.pane` and `s<N>.changes.style`, the same as a session, until you
leave the PR or close its split. The first view of a base and head reads GitHub; later
views, and agent sessions linked to the same PR, reuse the stored diff. An
unavailable or oversized PR is explained in the pane.

The Agent sessions side-panel section distinguishes loading PR details, loading
sessions, failed requests, and an empty result. Failed session requests offer Retry.
Hover a truncated session name to see its full name.

Check all five tab URLs, the Labels section, author avatars and display names, row selection and
context menu, favorites add/remove and collapse/empty visibility, filters, sort,
illustrated empty states, loading, errors, and pagination after filtering. Use
Open in new split from a PR row's context menu; verify the Reviews list stays in
the original split and the PR appears beside it. Open a favorite from the global
sidebar, return through the breadcrumb, and open a copied link in a second split.
Open a PR's Changes pane; check the file tree, a file's diff, **Unified / Split**,
refresh after new commits, and that reloading with `s<N>.changes.pane` in the URL
restores the pane. Check session loading/error/empty copy and full-name tooltips.
Check both status tabs and the menu's individual statuses. Confirm Closed includes
merged PRs, custom multi-status choices hide the tabs, and Clear filters returns
to Open. Combine status with a repository filter while loading another page.
Repeat on touch. Check the tabs follow search and filters, and that the topbar
shows Reviews after narrowing or collapsing navigation.
Check zero, one, and multiple linked sessions in PR rows and beneath the detail
title, including keyboard activation and a long name. Open the count menu, choose
a session, and confirm the PR row was not activated. Check permission-denied and
loading session previews remain disabled.
Use existing PRs and do not modify hosted data.

## Create a task

On touch devices, task creation opens in a bottom sheet with a drag handle and
scrollable, keyboard-aware content. It opens at 70% of the screen, with the
description filling the room above the properties; the keyboard shortens it.
Opening it from `+ Task` or Home's `+ New` raises the keyboard with the title
focused and the caret after any text. Its glass pane has broad screen-scaled
corners, an 8px outer inset, and a blurred backdrop, matching the create and
filter sheets. Its header has `Continue editing in split` on the left and
`Create Task` on the right, with a text-only `Clear` 32px to its left once the
draft has changes, and no close button. When the
keyboard leaves too little room for the whole composer, the header pins to the
top of the sheet (with a solid background only while pinned over content), so
`Create Task` stays in reach. The properties sit on a single line that scrolls
horizontally, with the `Share with <team name>` switch below them. The sheet
has no `Create More` switch and no similar-tasks list. `Create Task` shows no
keyboard shortcut on touch. Assignees, Project, Tags, and Due Date open their
pickers in a full-height sheet stacked over the composer (`PickerSheet`), with
Cancel, the property's name, and Done: picks apply on Done, Cancel or the
backdrop drop them, picking keeps the keyboard up, and a single-choice Project
or a date applies its pick at once. Status and Priority keep their dropdowns,
which leave focus in the title. Tapping a pill doesn't take focus, and closing
a picker sheet returns it to the title or description with its caret, so the
keyboard stays up throughout, except in the Start and Due Date sheets: date sheets
hold focus themselves, so the keyboard drops until their search is tapped. Desktop uses
the centered composer dialog. Both layouts are views in
`apps/web/src/features/task-composer/views` composing the shared
`TaskComposer` parts.

Task templates require `enable-task-templates` (locally, set in the stack's
flagPig dashboard). With the flag disabled or loading,
verify desktop and phone composers still create ordinary tasks and pin selected
properties, without template controls or template requests. Saved template edits
must remain separate from the task draft. Disable the flag during an edit or save:
the task draft returns unchanged, and late responses must not apply template
fields. Re-enable after readiness to recover the template edit and retry with the
same creation identity. Create More must not reapply saved defaults while off.

Desktop places the secondary template selector at the left of the header, then
Clear Draft, expansion, and Close on the right. Without a selection the trigger
reads No template with the menu's blank-page icon; selecting one shows its name.
The anchored searchable dropdown lists No template with a blank-page icon,
then templates grouped under Personal and the current team name, then New
template at the bottom. A check marks the
selected row. Managers get an edit action on hover or keyboard focus; touch
keeps it visible. Empty collections and unmatched searches show a brief empty
state. Search takes focus when the dropdown opens, so typing filters at once.
ArrowDown from search enters the menu; Escape dismisses it. On touch,
keep the existing picker sheet, which leaves its search unfocused until tapped. With cached templates and delayed property definitions, the trigger still opens the picker, but loaded rows cannot be selected until the definitions are ready. Once ready, selecting a row applies it and closes the picker.

Browse saved templates without edits: each selection replaces the previous
fields, defaults, default task title, and description instead of combining
templates. No template restores the starting fields and task text. Contextual
Source values and explicit launch property presets stay intact. After editing
properties, title, or description, switching asks for confirmation; Cancel
preserves the current draft. Existing
prefilled task text also requires confirmation before a template replaces it;
No template restores that text. Clearing a field or removing a property also
counts as an edit. Reopening a saved draft preserves this distinction. The
Customer / Contact row participates in defaults without duplicate property pills.

New template and Edit open their own editor dialog after the picker finishes closing. Confirmed cancellation restores the unchanged task. The header contains a bare neutral layout icon and a wide name with matched placeholder sizing, maxlength 120, and a persistent underline instead of a ring. New names start focused; blank names disable Save. Delete stays in the header, with a trash button on phones. The single Share with team switch in the footer sets ownership for new templates and stays disabled when editing. The created-task sharing default is captured from the original draft and is unchanged by this ownership switch; use the ordinary task composer and Update template to change that default.
The ordinary task title, description, and fields remain below
the strip. Both hide Attach and Create More. Save template
saves only the template, then returns with its fields applied. Existing task
title, prose, and attachments stay intact; blank title or description takes
the corresponding saved default. Later template switches still confirm before
replacing that text.
Cancel restores the task draft, including rich text and attachments. Closing
and reopening must not replace the task draft with template edits. Source links
are never reusable defaults.
Use a personal template's Edit action with saved Assignee or Project defaults.
It must open the saved defaults without applying them to the task draft; Cancel
must restore that draft unchanged.

Template date fields use one flat searchable rule list in the popover or filling phone sheet, with no Fixed/Relative tabs. New starts default to apply day (+0), labeled Immediately; either date can be cleared. The use-day group is labeled When used. On desktop, search takes focus when the popover opens; phone sheets leave it unfocused until tapped. Typing a number offers day/week rules and a fixed calendar day. Custom date opens the calendar. Relative starts count from apply day and due dates count from start, falling back to apply day; rows show their resolved dates. Whole weeks display as weeks and negative rules read before the anchor. Phone Cancel discards tentative picks and Done applies them.
Change the draft start and verify the due date follows; edit due directly and
verify later start changes leave that due date unchanged. Template rules must
remain unchanged by those draft edits. Verify midnight and daylight-saving
boundaries in the device's time zone, cancellation/recovery, and Create More.
Recover an interrupted or flag-suspended template editor after local midnight;
its relative dates must retain the original apply day, separately from the task draft.
Existing templates with absolute property defaults keep using fixed dates.

Changing an applied template's fields (one property, such as Priority, is
enough) or task-sharing switch adds an accent dot to its button and selected
picker row. Task title and description changes alone do not add the
dot. Keep the existing property pills without per-field dots. Managers get Reset
and Update template at the bottom of the picker, following saved-view actions.
Reset restores fields and task sharing without replacing the task title or
description. Update template saves fields and task sharing immediately but keeps
the template's saved title and description. Conflicts leave the current task draft available. Delete template
appears as a small secondary text action beside Close in template mode, or the
shared icon-only action on touch. Its existing confirmation must leave existing
tasks and the preserved draft unchanged; deleting the selected template only
detaches its selection.

Create More uses Create another and reapplies the selected saved defaults,
including task title, description, and sharing, to each fresh task, discarding
task-specific edits while retaining launch presets. Change the sharing switch
before submission: that task uses the override, while the next draft restores
the saved default without a changed-field dot. A template without a sharing value
leaves the switch alone. Test both shared and private defaults, including a team
template with sharing off and a personal template with sharing on. Confirm the switch is hidden without a
team and stored sharing is ignored. Reopen task and template-editor drafts to
check each switch value; Cancel restores the underlying draft's switch. Verify personal/team creation, draft
preservation, field-only update
and reset, no-template selection, repeated Create More, editing, cancellation,
conflicts, and deletion. Touch retains the tall composer with Cancel and Save together in the footer. The ownership switch also stays in the footer on phones; Delete remains icon-only. Check that the new-template
name receives focus, the task title edits the saved default rather than the
template name, and Back or Cancel restores the draft.
At narrow desktop widths, the dropdown stays within the viewport.
With and without a selected template, Create another must not show an
unconfirmed-draft recovery banner during submission. Failed unconfirmed attempts
remain recoverable; successful attempts never enter the recovery list.

After creation, the `Task created` toast shows primary `Open` and, on desktop,
secondary `Open split` to its left, with a close icon instead of Dismiss.
Touch devices omit `Open split` and the close icon. Either action immediately dismisses the toast before opening
the task. Verify the toast at phone and tablet widths with touch
emulation: the message and action fit without clipping, and `Open` visits the
created task in place.

1. Click the `Task` button (or `Create` → `Task T`, or keyboard `c` then `t` with search mode off).
2. A dialog opens with the title contenteditable focused (placeholder `New task`), plus
   `Add description...`, and property buttons: `Not Started` (status), `Priority`, assignee
   chip (defaults to you), `Due Date`, `Project` (when Projects is enabled; the standard
   property dropdown, listing projects), `Change or select tags`, a desktop-only `Create More` switch,
   and `Create Task Ctrl ↵` (`Create Task` alone on touch). `Attach image or video`
   (paperclip) sits just under the
   description, above the property buttons. If the chosen project can't be
   set, the task is still created and a toast says it wasn't added to the project.
   The `Share with <team name>` switch in the footer's left corner (hidden when you
   aren't on a team) defaults to on and remembers your
   choice in local storage across composer openings and page reloads. Recovered
   submissions use their saved sharing choice without changing this default. Hovering it
   explains whether the task will be visible to your whole team or only to you and
   the people you share it with. The choice also applies to Create More, continuing
   in a split, and tasks created from a project.
3. `type_text` the title, then press **Ctrl+Enter** to create, or tap `Create Task` on
   touch (the button enables once there is a title). Dialog also offers `Continue editing in split` to open the
   task as a full document.
   Creating shows a `Task created` toast with `Open` (and `Open split` on
   desktop) as soon as the server returns, then copies the task link in the
   background. A denied or prompted clipboard write never delays or replaces
   that toast.

The property row adapts when the launching pane supplies a task-composer preset.
The app shell's creation-context provider snapshots the focused pane's preset
before the composer opens. It reads the layout's existing focus accessor, not a
global context registry; no detail fetch or navigation-state capture is needed.
Without a preset, the standard property row and draft are used. The shared
composer's only CRM gate is the Customer / Contact pill below. Create-menu actions, shortcuts, and pane buttons
capture the provider during setup and read the preset when invoked.

For people who can use CRM (signed in, in a team with CRM, with access proven;
not while the check is pending or after it fails), every opening of the
composer, and Universal Input's task mode, shows one **Customer / Contact** pill, a single-choice picker of companies
and contacts that writes the Companies and Contacts properties. Picking a company
leaves the contact unset; picking a contact also sets its company, and the pill
shows the contact with both named on hover. A team with no CRM records sees the
pill with "No customers or contacts found". Neither property is offered separately
under **Add property**. Creating a property there under a look-alike name
(`Contact`, `Company`, `Customer`) shows a note with **Use Contacts** or **Use
Companies**, which opens that property's own multi-select picker on the draft's
current value; picks add to it. The pill then shows the record, or a count when
there are several, and its hover card names them all. SDK
`tasks.create({ customer })` and `task.setCustomer(record)` write the pill's
values for agents, replacing both properties' values.

Customers supplies its preset. Record-level task
creation prefills the company or contact, including the contact's company when
already loaded. **Add property** opens the same property
editor as the document/task side panel: search by name or type, select a property
and enter its value, or create a property from an unmatched search. Assignments
and values stay in the task draft until creation; opening or closing the editor
preserves other draft values. Tag selection continues through its separate Tags
picker. CRM drafts are isolated from the ordinary task draft and from other CRM
records; reopening restores added properties as well as their values. **Clear Draft**
restores that view's preset.
Later flag, focus or record changes leave the open draft and associations intact,
even between launch and mount. The next opening uses the current context.

Task creation requires a connection. Before any create request, the composer
saves a separate copy of the title, description/editor state, properties, and
sharing choice on this device. Pending submissions do not expire and survive an
app restart. Reopen the same task composer context and choose **Recover: <title>**
to continue an unconfirmed draft; **Clear Draft** (**Clear** on touch) discards that recovered copy.
Explicit logout removes these account-scoped copies. Recovery does not submit
anything automatically: check Tasks before retrying because a lost response may
mean the task already exists. A submission still in flight cannot be recovered
or submitted again. Recovered drafts create one task at a time.

**Create More** keeps newer input separate from its pending submission. A late
success removes only the confirmed submission; failure leaves it recoverable
without replacing newer text. Continuing in a split has the same durable save.
A confirmed create retires its saved copy before history/project follow-up work,
so a failure in that follow-up does not present an already-created task for retry.

Tasks are documents under the hood (creation hits `POST /dss/documents/create_task`), so they
also show up in Files/`All` and in AI-chat document listings.

To bring tasks over from Linear, Jira, Asana, and other apps, use the **Import
tasks** card at the bottom of the Tasks sidebar; see
[Import from connected apps](setup-cards.md#import-from-connected-apps).
Asana goes through the reviewed importer only with `enable-asana-import` on.

### Source experiment

With `enable-task-source-property` enabled, **Create task** from an email thread,
a channel message, or a document selection opens the composer with **Source**
already populated and visible. Source is the existing single-item entity property,
not description text or an external URL field. Channel sources retain the exact
message ID, including replies. Existing description mentions remain unchanged.
The local override is `VITE_ENABLE_TASK_SOURCE_PROPERTY=true`; development builds
enable the experiment by default, while production defers to PostHog.

Open the linked item from Source, or use its picker to replace or clear the value.
A task opened without a source preset can add **Source** through **Add property**
and select an existing Macro item, such as a document or task. Source uses the same
mobile picker sheet as other entity properties. Arbitrary external URLs and
multiple sources are outside the experiment.

Verify email and channel task buttons before entering any composer text: Source
must already show the link glyph and originating item's icon and title, without
a `Source:` prefix. Confirm both glyphs stay vertically centered with the title
on desktop and touch. Create the task and reopen it to confirm Source persists.
For a channel reply, follow Source and confirm the exact reply
opens; open and dismiss the picker without changing the value, then repeat.
Replace Source with a document, clear Source, and recover an unconfirmed draft to
check the selected value survives. Repeat on touch with the stacked picker sheet.
Disable the flag and confirm the original task-button behavior remains unchanged.

## Projects

Choose a view in the `Projects` section in Tasks, or open
`/app/component/tasks-projects` for All projects. Project view links use the Tasks
search namespace: `tasks.tab=my-projects`, `projects`, or `created-projects`.
The collection header keeps its title/navigation on the left and search/filter
controls on the right. Built-in scopes and saved views stay in the shared Tasks
sidebar, without header tabs or a saved-view selector. In project detail, the phone title island shows the project appearance
and name; its actions share, copy the link, or rename when editing is allowed.
Phone detail stays one page rather than switching Overview and Tasks.
On desktop, Tab, Shift+Tab, `1` and `2` (`3` for Time, with time tracking on) switch Overview and Tasks while the
keyboard is on the project (its task list, or nothing focused); in a field,
the description or on a button, Tab is focus order.
Projects use the same list rows, property cells, selection, group headers, and
keyboard navigation as Tasks. On touch devices, where the list fills a phone or
a tablet's narrow list pane, there are no column headings and no checkbox
column, as in the Tasks list on phones: each row is the project's name followed
by its Status, Priority, Assignees, and Due date icons. On desktop, when the
list is narrower than 840px, those columns show their values as icons and their
headings as icons with tooltips, as the Tasks list does, and Tasks and Updated
leave the grid without an empty column. Search (`Cmd/Ctrl+F`), `Sort projects`,
`Group projects`, and `Filter projects` sit above the list. Groups default to
Status; choose None, Priority, or Assignee to change them. Click a group header
or use the list's disclosure keys to collapse or expand it. Sort by Updated
or Created. Filters include Status, Priority, and Assigned to me;
`Filter due date` provides From and Through bounds and `Clear dates`.
Search and filters apply before pagination. Scrolling or navigating near the
end loads more projects; `Load more projects` also continues the list.
Keyboard movement changes focus; Enter opens the focused project and
Shift-selection opens it in a new split. Folders remain separate in Files.

The Projects list shows a 14px progress ring immediately after each project name,
inside a 22px tooltip target. Counts describe the permission-aware, unfiltered
project summary rather than the current task filters. The ring is empty when
there are no tasks; Status, Priority, Assignees, Due date, and Updated remain
separate desktop columns.

An empty Projects collection uses the same centered EmptyStatePanel: “No projects
yet”, “Group related tasks into a project to track them together.”, New project,
and the book-icon Documentation action. When filters or the selected scope hide
all projects, show “No projects in this view” with the standard filtered copy and
Clear Filters when editable filters or search are active. Clearing removes those
filters and search, not the selected built-in scope; scope-only empty views do not
show a no-op Clear Filters action.

On desktop, **Project layout** offers **List** and **Gantt**. Gantt shows one
bar per visible project from Created at to Due date, or from its due date when
that came first, as task Gantt does, using the same search,
filters, sort, grouping, and pagination as the project list. Click a project
label or bar to open its overview. Right-click either for its project list menu.
The same timeline settings apply as in task Gantt, and with the start-date flag
on, project bars start at the Start Date and drag the same way.
**Load more projects** continues the chart.
The selection persists in `projects.layout` and restores with the navigation
entry. Projects without a due date have explicitly open-ended bars. Mobile
continues to render the project list.

Right-click a project row for its context menu; the row takes focus, as in
Tasks. Every project offers `Open in new split` (disabled when no split fits),
`Copy Link` (the Overview link), `Copy ID`, and `Share`, which opens the same
Share menu as the project's top bar. Edit access adds `Rename`, which opens a
name dialog, and the `Set status` and `Set priority` submenus; owners also get
`Delete`, which confirms first and leaves the project's tasks in place.
Right-clicking one of several checked rows acts on the whole selection and
offers only `Set status`, `Set priority`, and, when you own every project,
`Delete`. A partially failed delete keeps only the failed projects in the
dialog for retry. On phones, long-press a row for the same actions in the
bottom action drawer, without `Open in new split` and with each Status and
Priority choice as its own row. Use disposable projects: these actions change
hosted data.

Project rows in shared lists (Home's Projects filter, Search) use the shared
row menu: `Open in new split`, `Copy Link`, `Copy ID`, and `Share`, plus
`Rename` and `Delete` on projects you own. These rows carry no access level,
so an editor who doesn't own the project gets neither; several owned projects
offer only `Delete`. The dialogs are the Projects list's own.

While a project page shows its Overview, Cmd+K lists `Copy link` and `Copy ID`
(the same URL and id as the title menu), plus the tag and notification commands
its Home row offers. In the Tasks section, Cmd+K and Shift+Cmd+C act on the
focused task row instead. In Home's project preview the commands live in the
preview's own hotkey scope, so they apply once the cursor is in the preview.

`New project` and the global Create menu's `Project` action (C, then P with search mode off) open
the same native composer host and layout as task creation,
with a project name, a Markdown description (`Add description...`), and the
shared property pills for Status, Priority, Assignees, and Due date. Team
sharing is enabled by default. As in the task composer, Enter or ArrowDown in
the name moves to the description instead of creating the project; Escape, or
ArrowUp/Shift+Tab at the start of the description, returns to the name. The
description seeds the project's Overview description.
Project Status offers `Not Started`, `In Progress`, and `Completed` in the
composer, list, and detail/side-panel pickers. The Status filter uses the same
three choices. Task statuses are unchanged. Existing project values from the
previous status catalog remain visible until an editor changes them.

Submit with
`Create Project` or Cmd/Ctrl+Enter from the name or description. `Continue
editing in split` preserves the name, description, properties, and sharing choice; `Clear Draft` resets an uncreated draft.
Leaving a property unset keeps its normal server default.
Submitting closes the composer at once; a full composer returns its split to
Projects, and Back skips the submitted composer. One request creates the project
together with its selected properties: a value the server rejects fails the whole
create, so no half-configured project is left behind. When the server answers, a
`Project created` toast offers secondary `Open split` to the left of primary `Open`,
with a desktop close icon instead of Dismiss (on touch devices both actions open
in place); nothing navigates on its own. The Projects list then
refreshes in the background to include the new row. If creation fails, the
composer reopens as a popover with the draft and the error.
Closing the popover without submitting keeps the underlying view open.

Opening a project from Tasks keeps the Tasks workspace and its navigation.
Home rows instead preview it inline with a Home return breadcrumb; touch and
explicit split activation still use this full Tasks workspace. Desktop and
tablet keep Overview/Tasks tabs (and Time with time tracking on), with compact icons when space is limited.
Phones keep the one-page project layout and caret-only Back, project-title,
Share, and Details header islands. The project-title menu retains Change icon,
Copy Link, Share, and permission-aware project actions. On desktop/tablet Overview, Cmd+K also
offers the project's Copy link and Copy ID commands; the task list retains its
own row commands. In Tasks, an outlined circular search button expands into a
focused `Search in <project name>` field.
Escape leaves the field with the query kept; Close clears the query and
restores focus to the button. The desktop
task toolbar keeps one 32px Add task dropdown with New task (C) and Add existing
tasks; opening the menu alone never creates a task. On phones, the One page
Tasks heading has Filters and the floating Task control uses MobileCreateMenu.
Tablet Overview also offers a floating task-creation control. The project's
Task control takes the shared floating slot while available; loading and
read-only states use the ordinary page action. Creation controls yield to the
keyboard and focused inputs.
Opening an associated task extends the breadcrumb trail; choose the project
breadcrumb to return, or Projects to restore the collection with its filters,
groups, and scroll position. Project URLs retain identity and section:
`/app/tasks/projects/<project-id>/overview` (or `tasks`). Share, and Copy Link
in the project title and Projects row menus, copy `/app/initiative/<project-id>`,
which opens the project in Tasks; pasting it, or an older
`/app/component/initiative-view~<project-id>~overview` link, into a markdown
editor inserts a project mention. A link to a comment in a project's discussion
(a comment's Copy link, `initiative-view~<project-id>~overview~<message-id>`,
or a Tasks project URL with `s<n>.project.discussionId`) inserts a project
mention carrying `comment_id`, which opens the project at that comment.
Project properties live in the shared floating information panel and honor
project access. People who can use CRM (the task panel's audience) also see
empty **Companies** and **Contacts** rows there, desktop and phone, as on a
task: **Add** opens the company or contact picker, the first pick saves, and
the panel's **Add property** doesn't offer them; the record's **Projects** tab
then lists the project (see the CRM guide). Everyone else sees neither row,
set or not, as on a task. Editors can rename the project; its owner can delete it.
Deleting a project leaves its tasks in the workspace. Deleted from its own
title menu, the page keeps showing the project, with the dialog's Delete
pending, until the server answers; then, with no toast, its pane goes back
at once to what was open before the project. When nothing was, the split
closes if others are open beside it (a project opened beside the Projects list
leaves that list alone, not twice), and otherwise shows the Projects list,
which no longer lists it. Neither the app's Back and Forward
nor, on the web, the browser's reach it again in any split. This also holds
after reloads for the tab's newest 100 recorded browser entries.
In the desktop and mobile apps a webview's own Back
(such as a mouse back button it handles) can still reach it.
Opening a project without access shows `You don't have access to this project`
with the same Request access row and access level as documents. The owner
reviews it under Share's `Permission requests`, and once granted the open
project loads in place. Losing access while the project is open switches to
that view through the project skeleton, without a `Project unavailable` or
stale `Access requested` flash. A deleted project shows `Project unavailable`
with Try again, also when it is deleted while its request view is open.

Project information panels start closed and float over the content at every
width, both in the Tasks project view and standalone initiative blocks. Opening
the panel does not resize the content; use its toggle or click outside to close.

After Properties, the panel lists **Referenced by**: the database and pipeline
rows whose Projects cell names the project (GraphQL `referencingDatabaseRows`
and `referencingPipelineRows` on the initiative, each at most 200), only those
the viewer can open (a database grant; for a pipeline, its own grants). A
read that succeeds with no rows shows no section, so a project nothing
references has none. A read that fails with nothing to show keeps the section
with "Couldn't load what references this project." and Retry. A row is the
References row: its icon and title (a deal's company or contact, named through
its pipeline when the viewer can't open the record, as the pipeline's own
cells do; a database row's first column, `Untitled row` when that holds no
text) with the database or pipeline name after it. Clicking (Shift-click for a
new split) opens it where it lives: a deal on its company's or contact's page,
a generic pipeline's row on its pipeline (pipeline routes cannot target a row
yet), any other row in its database at the row (through the database route's
`rowId`, so in place and on phones too). The 200 counts only rows the
viewer can open: each read takes up to 2,000 matches before checking access. The list reads `cache-and-network` as the project opens and again when a
Projects cell is written here or projects revalidate (pushes, reconnects).

Share (or Cmd+S) opens the same Share menu as tasks and documents: the
`To: Email or group` field, optional message, access choice, and `Share`
action. Only the owner can share; other members get Copy Link. Owners can open
`Manage collaborators` from People. The usual team and link-access controls and
Copy link action use the same menu as other entities; copied links open the
project's Overview. Access changes also apply to the description. Sharing to a
channel posts a native project chip, which opens the project in Tasks; channel
attachments list it in their Projects section.

Assigning a person to a project also adds them as a collaborator with edit access.
Clearing the assignee leaves that access in place; the owner can remove it through
Manage collaborators in Share. Removing a collaborator does not clear assignees.

Project Assignees also offers the same agents as task Assignees, in the menu's
Agents section, and holds at most one agent. Choose one in the project composer,
the Overview **Assign to agent** pill (or the agent's own pill), the project
list, or the Properties side panel; dismiss the picker to save. Overview shows
the agent as **<agent> project agent**, after the people's Assignees pill. When
the save would give a project that has live (not deleted) tasks a new agent,
the web app asks first, from every entry point (pills, Properties, the project
list and the property command menu): **Add <agent> to <project>?**
says it will work on every task created in or moved into the project from now
on, using your AI allowance, and that the N tasks already there won't be
assigned. **Add agent** saves; **Cancel** saves nothing. It is a modal on
desktop and a full-width sheet on phones; a project with no tasks saves without
asking. Existing agent permissions still apply: private agents run for their
owner, and shared team agents run for team members.
A task created in or moved into the project gets the project's agent only when
it has no agent of its own; one with its own agent keeps it. Assigning an agent
to the project does not touch tasks already in it. Removing or replacing the
project agent changes no task and stops no session.
For verification, create a task from the project's Tasks tab, then move another
task into the project through `Add to project…`; both should start the assigned
agent's normal task session and show its message in the task's Discussion.

Overview's Description uses the shared collaborative Markdown editor on the
project's collab surface and saves automatically; its access follows project
access. Edit/owner access allows typing; view/comment access is read-only. Two
tabs on the same project see each other's edits live. The description is part
of the native project view and does not open a separate document block.
It edits like a markdown document body: `/` opens the commands menu (headings,
lists, checklists, quotes, code blocks, tables, equations, links, images,
video, dividers, and creating a task), `@` mentions, `:` emoji, `;` snippets,
and markdown shortcuts work. Tables have the document's insert, resize, move,
and delete controls; blocks have drag handles; files and images can be pasted
or dropped in, and items dragged from lists insert mentions. Mentions in a
description are not tracked as document references, so mentioned users are not
notified. Document-only tools (comments, tags, AI writing, find and replace) are
not available in descriptions.
Discussion appears below the description, using the same discussion component
as tasks. The surface has the project's id and is created on first open, or at
creation when one is given (agents can pass a description). Projects no longer
have description documents; older ones are ignored and stay hidden from document
search, history, and Soup lists.
An unavailable connection shows `Retry description` without clearing saved content.

A task's project is its `Project` system property: one reference to the project,
set only on tasks. Setting it needs edit access to the task and the project;
removing it needs edit access to the task. The project's Tasks tab lists the
tasks whose Project property names the project.

On desktop and tablet, the project's Tasks tab starts with task search, controls,
and the selected List or Board layout; the project title and property pills appear
only on Overview. Use the same **Task layout** group to choose a layout. Both layouts
show only tasks linked to the current project and use the same filters and editors.
Layout, sort direction, and grouping use `projectTasks.layout`, `projectTasks.sort`,
`projectTasks.sortReversed`, and `projectTasks.groupBy` URL parameters, independent
of the main Tasks view's controls. Saved project entry state remains the fallback
when URL parameters are absent. Use
`Add task` → `New task` to create a task in the project: the composer opens with
its Project set to this project (change or clear it like any property), and the
create request carries it, so there is no separate assignment step. The new row
appears once the task is created. Desktop and tablet section tabs stay unchanged. Phones show one page:
title and property pills, a description of up to eight lines with Show more /
Show less, a Discussion entry, a Time row (with time tracking on), then Tasks. The description uses the largest
five-to-eight-line preview that leaves the Tasks heading and the first row's top
above the floating controls. Empty descriptions show the full placeholder without
clamping or Show more. The property row contains only property pills; open the
existing Details panel from its header island.
The header has caret-only Back, the truncating project title, Share, and Details;
there is no hamburger, Tasks header island, or Overview/Tasks switch. Returning to
the Projects list restores its hamburger navigation. Each project pane hosts
and measures its own header islands, and the summary starts below that inset.
The Tasks heading scrolls normally with the page and shows the progress ring,
completed/total count, and Filters. Group headers also scroll on touch; desktop
sticky group headers are unchanged.
One floating Task menu stays available at the bottom right, including at rest
and in empty projects. No inline Add task remains on phones; empty states keep
their explanation and Documentation link. The list reserves space below its last
row for the floating chrome. Back returns to the previous destination or Projects
for a direct link on both phones and touch tablets. Phones skip obsolete
same-project section entries; tablets retain their section history. Check 390px with a long name, expanded
description, grouped task scrolling, Back/Forward, Share, and Details. For a task
opened inside a project's route, the header caret, Android Back, and edge swipe
return to that project, including direct task links. Separately opened task panes
retain normal pane Back behavior; leaving the project does not reopen a closed task.

Choose `Add existing tasks` from Add task on desktop, or from the floating Task
control's stacked menu on phones. Search, select several, and confirm `Add N tasks`.
The phone sheet pins the search above its filling task list and the Add/Cancel
actions below it. Selections use accent checkboxes and keep the current row order;
Add is disabled at zero selections. Groups have 16px spacing without divider lines.
Next options/PageDown appends later loaded task pages. Escape or Cancel dismisses
without assigning tasks. Tasks already in this project are excluded. Adding a task
moves it from its previous project. Partial failures retain only failed tasks for
retry; request failures retain the full selection.

When the authorized project has no task IDs, all layouts show the centered,
borderless tasks empty state immediately, even while a filtered layout query is
pending. It says “No tasks yet” and “Add tasks to plan and track this project's
work.” Editors get a filled Add task menu; everyone gets Documentation with a
book icon, opening https://docs.macro.com/product/projects in a new tab. On phones,
use the floating Task menu; do not add a second inline action. If linked tasks exist
but search, filters, or hidden completed tasks remove them from the view, show the
shared illustrated task-results state: “No tasks to show” with filter guidance,
or “No matching tasks” with search guidance. Do not describe the project as empty.
On desktop, that task-results empty state also keeps the project's Add task menu
and Documentation action; read-only viewers get Documentation only.

### Saved project views

Use **Create view**, after the built-in project views and any saved views in
**Projects**, to start a draft. Configure project filters, sort, grouping, or
layout, then choose **Save view**. Name the view and optionally share it with
the current team. The same list appears in the desktop sidebar and shared
hamburger drawer on touch, without a project header picker or built-in tab strip.
Opening it reapplies its settings; search text and scroll are not saved. Assigned
to me and Created by me remain relative to whoever opens the definition.
On touch, hold a saved row for its options sheet; desktop keeps the hover More
menu. Rename changes its name/sharing, Duplicate creates a private copy, and
Delete requires confirmation.
Every creation or duplication appends a new draft to Projects; it never reuses
the current view. Dirty new project views ask **Discard** or **Keep editing** before leaving,
while clean drafts and already-saved views do not prompt.
Owners use Save changes for temporary setting edits; Reset restores the confirmed
settings. Leaving the collection discards temporary edits without changing the
saved definition. On phones Gantt definitions render as List without rewriting
the saved layout. Unknown definitions show an error instead of unfiltered rows.

The regular Tasks list includes a Project column. Its cell is a regular property
cell: clicking it opens the same entity dropdown as the other property columns,
listing projects. Narrow lists show Project as a compact pill after the row's
Status, Priority and Assignees pills. A project's Tasks tab hides the Project
column, pill and board-card property, since every task there shares that project. Right-click a task and choose `Add to project…` to choose or clear
its project. On mobile the same action is in the long-press menu. For a selection,
choose `Actions → Add to project…`; there is no separate assignment button in the
selection toolbar. A context action on a selected row applies to the selection.
Inside an open task, Project is a regular property: a pill beside Status,
Priority and Assignees below the title, and a row in the Properties side panel.
Both open the standard property dropdown, which searches projects; clear the
value there to remove the task from its project. `Add to project…` in the
title's actions menu does the same. Tasks show Project even before it's set,
and the `Add property` picker doesn't list it.

Desktop Discussion at the bottom of Overview uses the shared conversations system.
The Overview pane has the same jump-to-either-end button as documents (see
`documents.md`), left of the content column; the phone Overview, where
Discussion is an entry above Tasks, does not.
Messages appear oldest to newest, with the message input below them. The heading
collapses the section, and Load earlier messages adds older messages at the top.
View-only readers see “You have view-only access.” in place of the composer,
whether the discussion is empty or already has messages.
On phones, the newest root appears in a two-line card above an avatar group,
View discussion, and a caret. Avatars come from loaded messages; neither the entry
nor the Discussion sheet heading shows an overall count. Empty discussions show
Start a discussion without avatars when posting is allowed; view-only readers
see the same muted access notice instead. A discussion with messages still opens
for viewers, with the notice below the messages in the sheet. Tap to open
Discussion at half height; drag
the handle or heading up to full height, back to half, or down to dismiss. The
thread scrolls independently until its top. Start a discussion also raises the
keyboard. Typing expands the sheet to full height and keeps it there after the
keyboard closes; the pinned Add to the discussion… composer rises while the
thread shrinks. Dragging can return to half height after typing. Empty threads show
a centered discussion icon and Start a discussion above the pinned input. The send action appears with text. Closing/reopening retains the draft.
Messages, replies, and reactions stay attached to the project identity.
Notification links open Overview at the relevant discussion. Existing `activity`
URLs also open Overview and preserve the target discussion. Project history is
not included in this discussion section.
Click or tap the linked message to clear its highlight; the loaded discussion
and expanded replies stay in place. Following another message link highlights
its target again.

## Bulk delete

Tasks you own also offer **Delete** in their row's context menu (right-click on
desktop, long-press on touch; in lists, grouped lists, board, Gantt and Home)
and in the open task's header menu. It opens the delete confirmation described
below, which stays open until you confirm or cancel. A row's Delete targets
that task, except on desktop when the right-clicked row is part of a
multi-row selection: then it targets every selected task.

Select task rows with their leading checkboxes, choose **Actions → Delete items**,
then confirm **Delete**. On desktop the dialog opens with Delete focused, so Enter confirms
and Escape cancels. Selected rows disappear while
requests are pending, including rows loaded through grouped pagination. The
confirmation closes when the whole batch succeeds. After a partial failure it
reports how many items were deleted and keeps only failed items in the dialog for
retry; successful items must not be submitted again. Confirmed deletions are
removed from split histories once pending navigation settles, even if the dialog
is then canceled. When a directly opened task in Tasks, My week, Team, or a project has no
earlier entry, deleting it from its header or a row in another split closes its
split if another is open, otherwise replaces it with its owning list.
App Back and browser Back/Forward skip deleted tasks, including
tasks opened beside the Tasks list, inside a project, or from My week or Team;
this survives reload.
Cancel clears stale selection and focuses a surviving failed item or a live
neighbor; it does not undo successful deletions or run deferred email deletions.
After a partial deletion is retried successfully, focus uses a surviving neighbor
captured before deletion (next, then previous), rather than restarting at the top
of the list. If both neighbors disappeared, it falls back near the original list
position, skipping group headers and load-more rows.
Failed items return to Soup and search immediately, while successful removals
remain absent from both.
Successfully deleted items stay hidden until all mounted GraphQL Soup lists
revalidate successfully, even if the first refresh fails. Refresh is attempted
at most three times (one- and two-second retry delays); suppression expires one
minute after deletion finishes if revalidation remains unavailable.

For verification, use disposable tasks and delay only their DELETE requests:
rows should disappear before those requests complete. Then fail a Soup refresh:
successful deletes should remain hidden after the confirmation closes and clear
their suppression after a successful retry. Partial deletion failures restore
only the failed items.

## Other list actions

**Rename** updates the row title before the request
finishes, as well as updating previews. **Move to folder**, **Remove from folder**,
and **Duplicate** refresh mounted GraphQL lists after the server responds; a
manual page reload is not required. Duplication does not show a placeholder before
the server returns the new item ID. Use disposable tasks/folders for these checks.

## View and edit task properties

An open task shows its pinned properties below the title, with Status, Priority,
Assignees, and Due Date by default, plus Project when enabled. Task mentions and
document references show Status, Priority, and Assignees in their hover-card preview,
including properties that do not have a value yet. Click a preview pill to edit it
without opening the task; the property picker keeps the preview open while you make a selection.
Users with view or comment access see the same pills read-only.

Each GitHub pull request linked to an open task shows a pill beside its property pills
with the PR's status, title, `owner/repo#N`, and line changes. Clicking it opens the PR in
Macro in a new split (in place on touch devices); a PR Macro has not synced yet opens on
GitHub instead.

Assignees lists and searches you, current team members and available agents,
keeping each surface's existing search placeholder, styling, and selected-first
ordering when opening the picker. You are listed once, also without a team, so
an account with no team can assign itself (and see the item under **My tasks**
or **My projects**). Unsearched, it lists you, then team members, then people
outside the team; on a task or project (and in the task composer) agents follow
in their own **Agents** section (below); elsewhere they follow the people with Macro first. The Tasks Assignee filter shows
one **Me** row; other Assignee filters put **Unassigned** right after you. A search ranks names
as the @ menu does, lists an agent only when its name or handle holds the typed
words (not just their letters scattered), and never above a person whose name
matches as well. Team-member limits on the list never hide agents. The rule lives
in `@core/user/people-before-agents`. Rows stay in place while selecting or deselecting.
Initially selected outsiders remain visible and removable, including references
absent from contacts. They stay searchable for re-adding while the record stays
mounted, even after the picker closes. Unrelated non-team contacts stay excluded
from names and partial addresses.

Besides the selections kept listed above, the list suggests outside people
from two places, and nowhere else (not everyone you share a channel with or
have emailed; a whole address, below, finds anyone with an account): up to 50
who can already open the task or project you are editing, through a grant
naming them or a channel it is shared into that you are a member of
(`GET /entity/{type}/{id}/outside_team_people`, Edit access required; it reads
only the 200 newest grants naming someone, the 20 channels shared most
recently and 1,000 members of each, before leaving out teammates, so an item
shared very widely can miss someone), and the outsiders you assigned before,
newest first, up to
8, kept per user on this device (`macro:assignees:recent-outside:v1`, recorded
on pick, never for teammates, agents or yourself, and not while the team roster
is loading). The composer and bulk Set assignee have no single item, so they
offer only the recent ones. When you have a team and the list is not being
searched, the first of them gets an **Outside your team** heading (below the
selections pinned at the top) and a line separates them from the agents that
follow (on a task or project, the Agents section); a search ranks everyone as before, without the heading. Without a team
there is no heading. The people offered do not change while the picker is
open: who can open the item is held from the first current answer (an older
cached one shows until its refetch lands), so a later refetch waits for the
next opening, and a pick shows up as a recent one in other pickers the next time
they open. An outsider assigned while it is open, also by typing their whole
address, joins the section checked, under the name the picker showed, and can
be unticked there; people assigned before it opened stay pinned at the top. Team-member
limits on the list never hide them. Check that someone the task is shared with
by name (on a task shared with a few people) appears under the
heading on its row, detail and touch sheet, that assigning
them gives them the task, that someone assigned by address shows checked under
the heading once the search clears, and that they are offered on a different
task afterwards.

The same roster scope applies to task/project creation and editing, bulk Set assignee,
and desktop/mobile Assignee filters (the filters list recent outsiders after
the team, without a heading). In every Assignees picker (not the filters)
a whole address is an identity: it lists that exact person alone, a teammate or,
once `/user/get_names` finds their Macro account, anyone else, who is then
assigned like a teammate. For an address with no account, an existing task's
picker offers `Invite <address>`, which opens the task's Share with the address
filled in once the picker has closed. When Share reaches the address, the
picker's save adds `macro|<lowercased address>` to Assignees (a hover card's
editor is gone by then, so it reads the task's current Assignees first): the edit grant and
the assignment notification wait under that id (no email for the notification;
the invitee gets only Share's invitation) and become theirs when they sign up,
with no step at signup. Until then `/user/get_names_with_email` answers the id
as `no_account` and assignee surfaces (property text, hover list, picker rows,
avatars, and the Assignee filter in list and board menus, phone filter drawers
and search filters) show it dimmed as Invited; the name cache asks again every
30 s about the `no_account` ids an Invited label shows (`hasNoAccount`), while
the tab is visible, so the name replaces Invited without a reload. Other ids with no
account, such as email participants, are not asked about again.
Removing them is an ordinary unassign. In the composer, on a project and in the
command menu the picker says the person isn't on Macro yet; Share's own invites
stay share-only. Existing **Me** and **Unassigned** choices
keep their semantics; Created by and custom people fields keep their contact lists.
Check that a teammate absent from contacts appears and can be selected, that
a name or part of an address cannot select an unassigned outsider while their
whole address can, that an address without an account offers Invite on an
existing task and opens its Share, that sending it lists them as Invited (also
in the inviter's Assignee filter), that
their name replaces Invited within a minute of their signup and they can edit
the task, and that an existing outsider can be removed. Repeat with keyboard navigation and a touch picker
sheet; Cancel still discards drafts and Done still applies them.

On a task or project, and in the task composer, the Assignees menu lists
**People**, then an **Agents** section headed by one muted line: "Agents start
working as soon as you assign them, using your AI allowance." It offers only
agents you can assign by the server's rule: live agents (they run sessions and
aren't deleted) that are system agents or are owned by you or a team you are
in; never another person's private agent, and never classic Macro. One function
(`canAssignAgent` in `features/property/agent-assignee`) decides it for both
menus; the built-in session agents also follow the same rollout as message
mentions. The server refuses an agent you can't use; the menu offers a subset of the
agents it allows (it also leaves out agents behind rollout flags and retired
ones). The
assigned agent's row says **Works automatically**; with one assigned, every
other agent says **Replaces <name>**. A task or project holds at most one agent:
picking another agent saves the people plus that agent in one write, and picking
the assigned agent unassigns it. A task or project saved earlier with more
than one agent keeps them while only people change. The server enforces both
rules for every writer (the app, the SDK, AI tools): a write that would leave
two agents is refused with "A task can have one agent: <name> is already
assigned" (or "A project …"), and an agent the writer can't use with "You
can't assign this agent". The app shows the server's message in a toast and
keeps the saved value. Someone with no agent of their own
or their team's also gets **Create an agent**, which opens the agent setup.
Search by name or handle; matching agents stay in their section. On phones the
menu is a touch sheet (People, then Agents) on the task page, a task opened in
Tasks, a project or My week, and the project page.
The task title row and the Properties Assignees row show the people in the
Assignees pill and the agent in its own pill after it: **<agent> works
automatically** in the title row, the second part muted, and the agent's whole
name alone in the narrower Properties row. The agent shows its own picture, or
without one its initial in the avatar a person without a photo gets; Macro,
Cursor and Codex keep their marks. With no agent, someone
who can edit sees a dashed **Assign to agent** pill. It opens a menu of agents
alone, titled **Assign to agent** on phones: no People section, and a search
finds agents only. The agent's own pill opens the whole menu at its Agents
section. Lists, filters, search and grouping keep showing agents among
the assignees.
Select an agent in the task composer, then create the task to start its session.
For an existing task, add an agent to Assignees and dismiss the picker to save and
start the session. Discussion gains one message linking to the assigned agent's
session; progress and final answers stay in that session. The agent retains the
original task reference in its session instructions and updates the task's
description or status as appropriate. It must not post or edit discussion messages
unless explicitly asked. This also applies to task assignments inherited from a
project. When the task belongs to a project the assigning user can view, the
startup prompt links that project and tells the agent to read its current
description before starting work. The assignment instructions and task details
are private startup context; no message is posted as you. People can be
assigned alongside the one agent. Unassigning or replacing an agent never stops its
session. Removing an agent and saving, then assigning it again starts a new
session; saving an unchanged assignment does not restart it.
Work an agent teammate starts is held to fan-out limits. A chain of agent runs
that a teammate's assignment started may be two runs deep: when an agent in the
second run assigns a task to another agent, that agent posts "I didn't start on
this task…" in the task's Discussion and no session starts; mentioning it there,
or removing it from Assignees and adding it again, starts it. At most three
sessions caused in one teammate's chain run at once; the rest stay queued in
their sessions and start in order as earlier ones finish. Assignments people
make, and chains they started, are not limited.

Selecting Status or Priority dismisses the picker immediately, without waiting
for the save request. With the GraphQL cache active, the pill updates
optimistically while the request is pending. To verify, delay `SetEntityProperty`
on a disposable task: the picker should close before the response, and reopening
it during that delay should not let the earlier save close the new picker.
A failed save uses the mutation's rollback/error handling; it must not reopen
the picker or trigger a success refresh.

In the task list, setting an **unset Priority to Urgent** also updates before the
response, including when no priority assignment exists yet. Verify another task's
unset priority stays unchanged. First assignments target the normalized entity
through a fragment-rooted relation recipe: no flat/grouped Soup page discovery
or pre-save network fetch is needed, even with more than 128 cached pages.
Check a grouped-only row and an offline/reloaded queued edit as well.
Property-group moves read only mounted, enabled grouped queries and their loaded
continuations, never all historical cache variants. Verify that a move still works
with more than 128 cached grouped pages, that duplicate split views do not multiply
membership reads, and that closing/disabling a view stops its revalidation. Bulk
moves share membership reads for distinct entities; repeat edits to one entity
reread its installed optimism. Each durable mutation retains its own recovery
queries so partial failures and offline replay still reconcile correctly.
On success the temporary assignment is replaced
by the server assignment without a blank cell or duplicate property; failure
restores the unset cell. Bulk property edits install every optimistic layer before
the first HTTP response, while network requests retain durable queue ordering.
The bulk save remains pending until every queued item settles, including while
offline; queue acceptance alone is not success. Delay the second response after
the first succeeds: no success callback or refresh should run yet. Then reject
the second request: the bulk save reports failure, the first task keeps its
committed value, and only the second task rolls back. Repeat with both requests
succeeding and with the first failing before the second succeeds.

For multi-tab status checks, open the same task in several browser tabs
and change status repeatedly in the visible tab. Hidden tabs defer cache-change
refreshes for Quick Access searches, its channel list, and history, plus
cache-triggered GraphQL query rereads. Switching back catches up each affected
reader once against the latest cache state; closed readers must not restart.
Existing rows remain available while hidden. Initial loads, explicit requests,
saves, realtime cache writes, worker recovery, and the shared cache worker still
run. A query already fetching from the server must finish normally rather than
be canceled/reissued on return. Verify task status, mention search, and history
catch up after switching tabs, including when the cache-owning tab is hidden.

## Messages as tasks

In any channel composer, toggle the `Task` switch before sending to create a task from the
message.

### Nested sidebar tags

The shared sidebar tag tree renders tag names containing `/` with one child
level (for example, `Work/Urgent`).
Deeper paths remain in the child label: `Work/Customers/Acme` appears as
`Customers/Acme` under `Work`, alongside any actual `Customers` tag.
Use the caret to expand or collapse a branch. A folder-only parent expands without
filtering; clicking an actual tag selects only that tag, including when it has
children. Personal and team paths stay separate. Ancestors of restored selected
tags start expanded. Filter-menu options continue to show full tag names.

## Tasks — `/app/component/tasks`

Task navigation uses `My Tasks`, `All Tasks`, and `Created by me`. The desktop
sidebar has the full-width `New` menu and a collapsible list of task favorites;
tag filtering lives in the `Filter` menu. Favorite rows open their tasks.
Normal row and favorite activation replaces the list with the editable task
document; its originating-tab or saved-view breadcrumb returns to the list and its
header exposes Share and the task Details/Properties panel. Shift-click opens
the task in a new split instead. While the list is visible, `J` and `K` move
focus without opening a task until activation. In an open task detail, they
replace it with the next or previous task in the same filtered order.

When `enable-tasks-reviews` is enabled, `Reviews` appears above `My Tasks` as a
shortcut to the separate Reviews view. It lists accessible GitHub pull requests;
Open/Closed tabs below search and filters default to Open; Closed includes merged
PRs. Status also remains in the filter menu. Custom multi-status selections hide
the tabs except for the combined Closed preset.
The list topbar says Reviews at narrow widths or with its sidebar collapsed;
selecting one opens `/app/reviews/pr/<foreignEntityId>` with a Reviews breadcrumb.
See [Tasks](tasks.md#reviews-view) for verification.

The desktop `Create` → `Task` modal uses the standard dialog panel, circular
icon controls, and a pill-shaped `Create Task` button with 16px outer padding.
The mobile task drawer keeps its layout apart from the wrapping footer described
above.

## Task status icons

Task rows show the custom circular status icon: empty for Not started, partially
filled for In progress or In review, checked for Completed, and crossed for
Canceled. Status group headers, property pills, filters, and pickers use the same
`TaskStatusIcon` renderer; a catalog's own status shows its category's icon
and header tint. Task @mention pills and @mention menu rows use the
same live status and update when a task changes. Pills show status only in their
leading icon; the trailing badges carry priority and the first assignee.
Lightweight previews fall back to the task completion flag until status
properties arrive; missing or unknown status without completion stays empty.
Navigation and creation keep the custom generic checked-square task icon.

![Task status icons in rows, mentions, and mention menu rows](images/task-status-icons.png)

The Task, Subtask, Project, and Tag entries use a wide menu with original icons and muted descriptions. Subtask opens a parent-task picker, then the normal task composer. Saving includes the selected Parent task property; if that link cannot be confirmed, keep the created task and show a warning instead of asking the user to create it again. Canceling either step creates nothing.

![Described task creation choices](images/creation-menu-descriptions.png)

**Add subtask** is in every menu that acts on one task: a row's menu (desktop
right-click, touch long-press) in the List, Board, Gantt and Tree layouts and in
other lists that show tasks, and an open task's title menu and command menu. It
opens the task composer with Parent task set to that task; saving has the same
checks as the `Subtask` entry. A list that creates its own tasks keeps the
subtask in its scope: a project's subtask joins the project, from the project's
list or from a task opened in the project's pane, and one made on a CRM
record's Tasks tab keeps the record. A selection of several tasks offers no
**Add subtask**, and neither does a list without task creation, such as a
teammate's Tasks pane.

Opening a row clears its unread state immediately; direct details mark read when
ready. See [reading items](notifications.md#reading-items) for failure, keyboard,
mobile, and email inbox checks.

## Project Files tab & Drive location (`enable-project-folders`)

When `enable-project-folders` is enabled:

- Desktop and tablet project detail headers include a **Files** section tab
  (`/projects/:projectId/files`), lazily provisioning the backing Drive folder
  for legacy projects via `ensureInitiativeFolder`. The tab displays
  project-rooted breadcrumbs, search, List/Grid toggle, inline subfolder
  creation, document/database/form creation, drag-and-drop move and upload, and
  **Open in Drive**. Task documents (`subType: 'TASK'`) are excluded from the
  Files view.
- Mobile project detail workspaces mount a dedicated 44px+ **Files** section
  above **Tasks** in the single-scroll layout.
- The project Details side panel displays a **Location** section with clickable
  Drive ancestor breadcrumbs and an owner **Move** picker (preventing moves
  into self or descendants). **Move to folder…** is also available from the
  project title menu, and the project composer includes an optional Drive
  location pill.
