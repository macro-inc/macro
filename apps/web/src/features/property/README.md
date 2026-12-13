# Property

Composable property component library for Macro.

Mirrors `src/features/entity`: small extractors (`Property.Icon`, `Property.Text`,
`Property.Chips`, ...) compose under a `Property.Root` to render property values
in any layout, replacing the duplicated `PropertyValue` / `CondensedPropertyValue`
/ `InlinePropertyValue` / `ListPropertyValue` trees.

`Property` is a module namespace (`property.ts` re-exports
`property-components.ts`), not an object literal: the editors import code that
imports `property.ts` back, and an object built there would read an editor
before its module has run whenever a page loads `@property` first. Add new
members to `property-components.ts`.

Debug page: `/props-debug` (LOCAL_ONLY).

`Property.Root` shows a pick from the moment an editor saves it until the save
settles and the source emits a newer property, and drops it if the save fails.
The entity editor also passes the names its picker showed, and `Property.Text`
and `ProjectLinkPill` show them while the picked entity's own read loads, so a
pick never shows a loading line. This holds only while the Root stays mounted: key rows by
definition ID, not property ID or object identity, so a property's first save
(which assigns its ID) and later emissions keep the same Root. Pass its
children as a function (`{(property) => ...}`) and render from that
property, not the prop you passed in. Save handlers keep their own caches
current, so `Property.Root` editors never refetch properties after a save;
side-panel collections own their refresh (below).
Emit strict assignment-link patches only after one explicit cache-record read proves the parent properties field is cached. Cold parents still enqueue the property write and retain a targeted post-commit revalidation; never relax generic missing-parent errors.

Task **Blocked by** and **Blocking** use the existing multi-task entity editor in both directions. The canonical system definition is named Blocked by; its UUID and serialized DependsOn key remain stable. Saves send only the opening draft's added/removed IDs through `setTaskProperty`, preserving concurrent unrelated links. The application replay adapter composes reciprocal assignments and Blocked state through the generic cache replay hook. `views/task-dependency-pills.tsx` supplies title and panel pills; only the dependency picker switches to a sheet on phones. Primary-task access permits aggregate Blocked state and opaque relationship IDs, not individual completion/deletion facts for inaccessible blockers. Keep optimistic unblocking conservative when unreadable prerequisites prevent proving the result. The shared cache owns rollback; never maintain a second relationship cache in a component.
Give each authored dependency delta a fresh durable mutation UUID; full-set slot coalescing would replace earlier unsent additions. Status assignments retain their existing slot identity.
Task replay reads only graph and status evidence, not completion-policy metadata. Retained caches without newly selected policy fields must keep reciprocal optimistic updates and must not invent a policy value.
Keep legacy Status schema fallback at the shared HTTP transport boundary, before browser/native queue settlement. Retry only an unknown setTaskProperty field with no execution path or partial data; never replay dependency deltas, policy denials, or transport failures through the full-set legacy mutation.

Adding blockers requires Edit on the blocked task and View on the blocker;
removing a Blocked by link needs only Edit on the blocked task.
Both pickers require Edit on the current task. Blocked by lists viewable
prerequisites. Blocking hides only tasks with known View-only cached grants;
missing, unknown, and failed permission reads keep rows available for server
authorization. Selected rows remain removable regardless of their cached grant.
Only dependency pickers refresh cached document grants, without network-only
permission paging or wider cached search windows. Retain opaque references.
Server saves authorize added blockers and changed Blocking dependents.
A rejected save rolls back the shared cache layer and Root's pending pick. Name an Edit-required endpoint
only through a failure-only fresh authorized read; hidden or unavailable names
stay generic. Both pickers exclude the current task and every ID in the
opposite canonical relationship property, including completed and opaque references; filtered
visible pills never determine eligibility. When the normalized dependency state is
unavailable, use the host's complete fetched properties, including definitions
hidden from the panel. An available canonical empty relationship overrides stale
host references. The selector uses its existing
excluded IDs accessor in both the desktop popover and phone sheet. Existing
selected references remain staged and unchanged through unrelated edits.
Both dependency pickers omit new choices whose authorized Status category is completed or canceled; unknown categories remain selectable. The shared category helpers accept task-scoped catalog metadata, including retained options. Existing finished relationships remain visible and removable; this picker-only filter does not reject API, SDK, agent, or import writes. Optional cached reads select only Status choice metadata, not relationship-value payloads, and preserve other cached properties.
Server self/direct-cycle rejection and the cycle toast remain race fallbacks.
Dependency read errors replace known values with one muted failure retry pill per direction. Details, inline titles, and task-list reference cells share the pill; status menus use a matching menu row. Keep the error episode mounted while retrying, replace the retry icon with a spinner, and announce once. Task lists reuse the existing batched search dependency source without per-row reads. Retry only dependency reads, never host property lists or unrelated queries.
Close the picker before awaiting settlement so an older save cannot close a
reopened picker.
`editors/selectors/entity-highlight-intent.ts` owns explicit pointer/keyboard preview intent; `lib/core/context/quickAccess/document-permissions.ts` owns optional cached-grant refresh. Keep provider generations and host composition in their callers. Desktop Blocked by and Blocking pickers use a roughly 320px menu, clamped to the available viewport width; phone sheets remain unchanged. A single task preview sits beside the menu (right first, flipping left when needed), sized to the available viewport. Pointer or keyboard movement onto a viewable task starts a short preview delay; the default highlight never loads a preview. Row changes reuse the preview surface, and opaque references never acquire previews.

Dependency pills and status badges reuse `extractors/PropertyTooltip.tsx` and its core property layout. Blocked by cards list only blockers; Blocking cards list only proven open dependents. Empty cards stay closed. Badge reads activate at the shared card’s delayed open intent, not pointer entry. Task-reference content shares `component/TaskReference.tsx`: whole-row buttons open authorized tasks through `usePropertyEntityLink` and `useSplitNavigationHandler`, including Shift-click splits; hidden members stay unnamed locks without preview acquisition. Dependency picker rows prefer the same reactive preview title as task-reference pills. Until a live identity is available, keep the current search row's title; never copy either title into local state. An explicit denial or deletion instead hides cached names and status icons behind the unavailable-task treatment. Callers own the hover wrapper’s footprint and preserve visual color overrides without duplicating spacing classes across the wrapper and status icon. Disabling a badge releases its reads and requires fresh hover intent. Let the badge paint beyond its slot and preserve the existing menu surface and multi-value header/divider. Cap dependency pills at 16rem or their narrower host, truncate single-task titles, and expose full titles on hover or keyboard focus.

Completed and Canceled prerequisites resolve blockers consistently in server reads, completion admission, and application replay. Shared icon components receive status/blocked facts only; task hosts compose dependency hover cards.

`queries/task-dependencies.ts` owns normalized primary task reads, related-state batches, and the dependency model. A task's dependency readers (status badges, pills, hover cards, status menus) share the task's `EntityProperties` read cache-first; it carries the task's state with `blockerTasks` and `dependentTasks`, so opening a task sends one dependency read and no related batch. The Soup cache cannot answer `soupEntity` reads, so a task host (`InlineTaskProperties`) starts the task's query at mount and provides it through `TaskDependencyQueryContext`; readers under it use that query instead of reading the task again when they mount. Only a reference added after that read (by a write) is read through `TaskDependencyStates`; a reference the read left unlisted is one the viewer cannot read. The read records which references it answered once, per query rather than per reader, because a write updates the task's record but not the read's lists: a reader that mounts after the write must still read the added task. Dependency pills do not hold the view open: they fill in from the properties read. Mount them once per host; a pill that remounts restarts its reads. Related facts use deduplicated 500-ID arrival-order batches, preserving sealed batch identities as pages append; the batch source exposes a refresh that re-reads unchanged IDs and awaits every active batch. Do not truncate historical relationship IDs to impose a batch cap: complete relationship counts and removal controls require every stored member. Total related-state work follows task degree, not account size; new relationship writes cap each endpoint at 1,000 references. The existing `lib/queries/properties/graphql/task-dependency-source.test.ts` suite exercises bounded related-state batches and cancellation through real query observers and a controlled transport. Soup lists project dependency properties, completion, aggregate Blocked state, and authorized open blocker IDs through `lib/queries/soup/graphql/soup-entity.ts`; do not restore the retired REST item mapper.

Use canonical server definition labels at API conversion boundaries and in views; do not rename Depends On in shared display transforms. Preserve IDs and serialized keys.

Task side-panel actions keep Status, Blocked by, and Blocking attached. Clear relationships through their editor instead of generic Remove from entity so reciprocal optimistic and canonical effects stay together. The existing status menu retains its search, touch behavior, options, icons, ordering, and selected presentation; only the blocker section and owner-policy Completed guard extend it. Removing a blocker is a separate tooltip-labeled button and never activates the task link. Its right-edge fade reuses `RowActionFade` from conversation rows, appears on hover/focus-within, and stays visible on touch without reserving row width.
The Completed guard reads `completionPolicyEnabled` from authoritative dependency facts; never infer policy from the viewer's team or an owner ID. The task's creation-time binding pins its personal or team controller across later sharing and membership changes. Missing controllers default off without changing scope.
Only primary dependency reads select completion policy; list/related batches and mutation receipts leave that metadata intact. Settings writes fence older responses and restart mounted primary readers (network-backed for that task from then on) after releasing shared subscriptions, without refreshing related batches, unrelated property queries, or disposed readers.

`extractors/PropertyEmpty.tsx` shares empty-value glyphs across task list rows,
board cards, group and column headers, and pickers: the wide ascending priority
bars at 30% opacity for no priority, a corner-dashed cube for no project, a
filled person in a dashed circular frame for no assignees, and `calendar-slash`
for no due date. No priority uses the same color and display box as Low/Medium/High,
without additional icon dimming.
In task and project lists, request `PropertyEmptyIcon.muted` for 50%-opacity
empty glyphs; intrinsically muted No priority artwork is not dimmed again.
`Property.Empty` uses the same treatment and 50%-opacity labels. Populated values
stay at full opacity.
Other empty properties retain the dashed circle. Populated project properties
use the regular cube icon through `Property.Icon`. Keep these state indicators
static and readable in compact rows. When composing a project icon separately,
pass `hideIcon` to `Property.Text` to avoid duplicate glyphs.
Status, Priority, and Date icons share a 12px default. List date icons use the
existing 16px compact-column override instead of stretching to the cell width.
Status and Priority selector dropdowns use 16px icons on desktop and touch,
including empty-value options.
Inline task and document title pills use 12px non-avatar icons on desktop and
16px on touch; assignee avatars retain their own sizing. Task title pills omit
the `Due date:` prefix and order Due date before Project and Assignees.
Side-panel Status/Priority values use explicit 16px icons. Side-panel Project
icons, including empty values, use 16px on touch and retain their desktop sizes.
Other callers can override the size.
`Property.UserStack` overlaps assignee avatars and their overflow count by 8px;
other avatar groups retain their shared spacing.
Editable list cells use the shared ghost `Property.Pill` styling. Project hover
cards use a cube header with the assigned value below it; empty Project hover
cards retain the one-line empty message.

The single-item Source property uses `SourceLinkPill` in composers, inline pills,
and the side panel: its item opens through the shared mention-link navigation,
including `specific_message_id`; its caret opens the host's existing picker.
Inline Source pills use the link glyph instead of a `Source:` prefix, followed by
the item's icon and title; side panels retain the separate property label.
Let the linked item's renderer fill its icon slot with `iconSize: 'fill'`; a
fixed-size child in a smaller wrapper shifts the icon below the label.
Empty Source values use the same link glyph; unsupported references retain the
ordinary property editor.

Every other single-value entity row in the side panel splits the same way once
it has a value: `EntityLinkPill` puts the item behind the name and the picker
behind the caret, and `ProjectLinkPill` does it for a project value, whichever
property holds it. A viewer who cannot edit gets the name alone. An empty
value, a person, and a value `usePropertyEntityLink` has nothing to open for
keep the one pill that opens the picker. Both pills take the name's click
through `useSplitNavigationHandler`, as mention links and collection chips do:
a press that moved focus to the name would hand activation back to its own
split after the click brings forward another split that already shows the item.

`EntityRowTags.collapse` connects to the host's shared priority-overflow controller.
Show at most three individual chips by default and keep the rest in overflow.
Measure actual title, tag, and control widths; collapse more trailing chips when
their combined content overflows, then truncate the title as a last resort.
Keep a sole tag as its named chip, even when the host requests fully collapsed
tags. For multiple tags, label the overflow chip “N tags” when every tag is
collapsed; use “+N tags” only when individual tag chips remain visible.
Hidden tags keep the existing overflow picker and hover actions. Keep the visible
chip count stable while a picker or its nested editor is active so resizing
cannot discard the editing session. A live sorted insertion keeps the active
chip visible within that count, then restores normal order on close. Key visible
chips by option ID so refreshed tag objects do not remount a picker or leave
collapse paused. Release active-picker state when a live update deletes its chip
or overflow trigger. While the tag picker is open, reconcile remote selections
and deleted options without resetting staged additions or removals. Preserve
staged intent through deletion rollbacks; exclude missing options when saving.
When editing ends, immediately re-evaluate new tags against the title's full
width, even if the title is already truncated.
Hosts without a controller retain their explicit or default chip limit.
After confirmed GraphQL tag writes, refresh only lists the normalized cache cannot
maintain so stale reads do not replace the committed selection. Match option-filtered
lists by property definition as well as sorted/grouped lists; leave unrelated lists
alone. Use the write's actual transport for refresh scope, even if the feature flag
changes while saving. REST writes retain refreshes for cache-maintained readers.
Tag chips, overflow chips, and inline tag pills retain their compact desktop
height on touch instead of adopting the shared button touch minimum. Only
the task-detail title-row tags selector uses the 36px touch target; document
title-row tags retain their compact height.

## Property editor

`PropertyEditorModal` is the editor that list rows and a multi-row selection,
an open item's commands and select, date and entity title pills open; the task
composer renders its
`PropertyEditorDialog` directly. The dialog has no title row for the items it
edits. Saving a value shows no toast: the value appears on the items once the
modal closes. Tag assignment shows none either, and the composer writes to its
draft without one.

When every selected item has one entity type, the modal's property list asks
the properties service for that type (`for_entity_type`), so it offers only
what those items can take: Parent Task, Subtasks and Time logged only on
tasks. A mixed selection lists
every definition. The create dialog uses the same type. The Properties panel
reads the same list for its entity, so the picker opens with it loaded.

A Link property takes its URL in the editor's search field
(`editor/link-property-editor.tsx`): Enter sets it, or adds it when the
property holds several links, and the item's links are listed below to remove
one at a time, with **Clear all** once there are two. With nothing typed no row
is highlighted, so Enter removes nothing until the arrow keys or the pointer
pick a link, and every save closes the editor (Shift does not keep it open, as
the listed links would be stale until the save lands). It validates and saves
exactly as the property row's link editor does (`utils/linkValues.ts`). With
several items selected no links are listed, and a URL replaces each item's
value.

Scalar `STRING`, `NUMBER`, and `BOOLEAN` properties use dedicated direct
editors (`editor/scalar-property-editor.tsx` and `editor/scalar-value.ts`)
instead of a single-row search list: the header shows the property's data-type
icon and name once, `STRING` and `NUMBER` render a direct value input with
explicit Save/Clear controls and finite-number validation, and `BOOLEAN`
renders selectable True/False options (plus Clear value when set). Picking a
property from the selector offers Back navigation (header button or empty
Backspace) to return to the property list.

Opened on a property definition for one saved item (a list row's shortcut or
menu, the command menu), the editor does not know the value the item already
holds until its properties are read. A property that holds several values
(select, entity or Link) lists nothing and changes nothing until then: a save
sends the whole value, so a pick would drop the values it hasn't read. A
property that holds one value is replaced either way and stays editable.
`SavedValueStatus` shows skeleton rows or, when the read fails, "Couldn't load
this item's …" in place of the rows. Tag assignment waits only while the tags
load, since unread tags would all look unapplied; a failed read still allows
tagging, as its saves are additions and removals the server merges. An
item's own copy of a custom property carries no options, so the editor takes
them from the property's definition.

The select, entity and tag editors list **Clear all** first when nothing is
typed and the items hold values (last, once something is typed). While that is
the first row, no row is highlighted until the arrow keys or the pointer pick
one, so an Enter pressed as the editor opens, or as its rows arrive, removes
nothing; ArrowDown then reaches Clear all, and typing highlights the first
match. The Link editor holds its highlight the same way whenever nothing is
typed. All four use `editor/guarded-highlight.ts`. The dialog mounts a fresh
editor for each property and set of items, so one reopened on another while
open never carries over a highlight the person moved to.

## Select option names

A select's value is option IDs. The GraphQL read of an item's properties
carries only those IDs and omits definition ownership; Status and Priority get
their options where they are mapped (`soupPropertyToProperty`), and the REST
read carries both options and owners. For the rest, `useEntityPropertiesQuery`
adds each custom select's options and each definition's `owner` from the list of
every definition the viewer can see (`withDefinitionOptions`), and holds its
answer until that list first loads, so the side panel, Record details, title
pills and their cards never show an option ID or misclassify a team-owned field
(such as a company's frozen legacy `Deal Stage`). Item actions and hotkeys keep
that list loaded, so it has usually answered before an item's properties do and
the hold costs nothing; keep the read on that unfiltered key, since a per-type
list is one more request after the properties answer. A failed list read shows
the values as they are, leaving non-system properties with GraphQL's placeholder
system owner so a company `Deal Stage` stays read-only until ownership is
confirmed as team- or user-owned.

## Adding a property

Picking a property, or creating one, adds it to the item empty and opens its
value field straight away: the host starts the add and does not make the
editor wait for it. The add writes an empty value, so a save of the same
property that started before the add was answered could reach the server first
and be cleared by it. `executeGraphqlEntityPropertyMutation` therefore holds
such a save until the add is answered, whether it succeeded or failed, up to
`ADD_HOLD_LIMIT_MS` (`pendingAdds`, in `lib/queries/properties/graphql/entity.ts`).
A save of another property is not held, but a save of several items goes out
in order, so a held one delays those after it. Until the save goes out, the
side panel shows the placeholder, "Not set". The hold lives in the page: a
value not yet sent is lost if the page is closed.

A value saved straight after the add shows with a temporary id before the
server names it. The title row pins a property only once it has the server's
id (`isTemporaryGraphqlProperty`).

The side panel skips an add of a property the item already carries: attaching
it again would clear its value.

## Add property popover

**Add property** on a document's title row and in the side panel header opens
`component/add-property/AddPropertyPopover.tsx`, a 320px popover under its
button, not the editor modal; the task composer passes `onClick` and keeps the
editor dialog. Its first step searches the definitions the
entity takes and doesn't show (`usePropertySelection`, without
`selectorHiddenDefinitionIds`; a provider with `pinnedPropertyIds` and
`onPropertyPinned` offers its unpinned properties, so picking one pins it), the
ones added most recently first (`recent-properties.ts`, per user and device),
and ends with **Create "…"** when no loaded definition has the typed name, or
the dependency property's earlier name (the server refuses a taken one). Picking adds the
property through `addDefinitions(ids, { openValueEditor: true })`: the provider
asks the chip of that definition to open its value editor once it shows
(`core/value-editor-request.ts`, claimed by `Property.Root`, which clicks the
chip's trigger but only focuses a `data-property-toggle` checkbox), so Escape
there leaves the property empty. Text, number, link and checkbox chips edit in
`ValuePopoverEditor`; other types keep `PopoverEditor`. A create in flight keeps
the popover open.

The second step (`CreatePropertyForm.tsx`) takes the name, one of the types in
a two-column grid, single or multiple values where the type allows, and team or
personal ownership, defaulting to the last owner chosen. Select types go
through an options step before creating. ⌘↵ (Ctrl+Enter) creates; Back and
Escape return to the search with its text kept, and Escape on the search closes
the popover. The popover's Escape is a capture listener on `window`, ahead of the
app's hotkeys; it ignores IME composition. Type, option and error handling are
shared with `CreatePropertyModal` (`utils/property-data-type.ts`,
`utils/create-property-error.ts`).

## Creating a property

`CreatePropertyModal` names the built-in property when the typed name duplicates
one that links CRM records (`utils/builtInSuggestion.ts`: Contact(s) for
Contacts; Company, Companies and Customer(s) for Companies), and for every type
but Any Entity adds that the type can't link to CRM records. Its **Use …**
button calls `onUseBuiltIn(propertyDefinitionId)`. `PropertyEditorDialog`
answers by selecting that property as if it had been picked from the list, so a
host that keeps the property out of its list (the task composer, which edits
Companies and Contacts through its Customer / Contact pill) still receives the
value through `onSave`. Such a host passes the property with its current value
in `properties` (the composer's `draftProperties`): the picker starts from that
value and adds to it, and without it a pick would replace what the draft
already links. Whichever way the create dialog closes, the editor's search
field takes focus back on desktop: left on the page, the next keys would reach
the app's shortcuts. That note never disables **Create**. Add a name there
only for a built-in property whose look-alike breaks something a person would
expect, not for every system property.

A name that is a built-in property's own (the whole name, any case) is
different: the server refuses it as a conflict, because built-in names are reserved
for user and team properties. The dialog reads the built-in definitions
(`scope: 'system'`), says the name is taken, and disables **Create**. It offers
**Use …** only when that property applies to the entity being edited, which it
learns from the same list narrowed by `forEntityType`; `PropertyEditorDialog`
passes the type the selected entities share, and a draft host supplies it
through its `PropertiesProvider`. If the list has not loaded and the request
goes out, the refusal (`isPropertyNameReserved`: a GraphQL error whose
`extensions.code` is `CONFLICT` and `extensions.reason` is `RESERVED_NAME`)
shows the same sentence in place of the generic create error.
The server also refuses a name the owner already uses (`NAME_TAKEN`) and
repeated option values (`OPTION_VALUE_TAKEN`); the dialog then says "A
property with that name already exists" or "Duplicate values not allowed".

## Assignee selection

The system Assignees property uses the existing selected-first ordering at opening
with the viewer, current team roster, outside people and available agents. The
viewer is listed once, also without a team, whose roster is empty. The Outside
your team section offers people who can open the edited task or project, followed
by up to eight recently selected outsiders stored per user on this device.
Composers and bulk editors offer only recents. Row positions stay stable while
selecting; a later refresh or recent pick appears on the next opening. Search
ranks all options together and a whole email address can discover one account;
preserve the existing Add/Change property and command-menu search placeholders.
Initially selected outsiders remain visible and removable, including references
absent from contacts. They stay searchable for re-adding while the record remains
mounted, even after the picker closes. Unrelated non-team contacts stay excluded.

This applies to task/project composers, property pills, side panels, bulk
editors, and touch picker sheets. References remain `USER` values. Custom
people properties keep their existing pool.
`src/lib/queries/team/members.ts` owns the shared non-suspending roster hook.
The property-aware wrapper in `editors/popover/EntityEditor.tsx` owns roster
scope, outsider retention, and roster-status UI. Keep that policy out of
`PropertyEntitySelector`; its empty-state content remains generic. Reuse existing
picker ordering, with section boundaries composed by `assignee-options.ts`. The command-menu
composer/bulk editor lives in `editor/entity-property-editor.tsx`; both editor compositions share
`editors/selectors/scoped-user-options.ts`.

`PropertyEntitySelector` handles keyboard navigation on its search input, before
an enclosing dropdown consumes the event. Do not move that handler to `document`:
Kobalte can prevent the arrow key's default before a document listener runs.
Ignore IME confirmation keys, including WebKit's key code 229; composing Escape
must cancel composition without dismissing the popover. Text and caret keys stop
at the search input: the menu's typeahead would swallow a Space typed after
letters, and its Home and End would move between items.

Outside a sheet the search input is a `combobox` whose `aria-activedescendant`
names the highlighted row; the rows, the create row included, are `option`s of a
`listbox`. `aria-selected` marks the highlighted row in a single-select picker
and the picked rows in a multi-select one. In a sheet the rows stay tappable
checkboxes.

Its list is uncapped for kinds without an explicit pool (every channel, say), so
it virtualizes and mounts only the rows in view (`PropertyEntityRow`).

A picker given `config.creation` (`EntityCreation` in `editors/selectors/types.ts`)
ends with a create row below its scroller (`EntityCreationRow`), last in keyboard
order: the creation's own label with nothing typed, which closes the picker and
opens a composer, and its named label for a typed name no listed entity has,
offered only once that search has answered. A named create keeps the picker open
until it resolves, then selects the entity like a listed one. `EntityEditor`
supplies one only for the system Project property, from
`features/projects/project-property-creation.ts`; the composer dialog belongs to
the editor's owner, which outlives each opening, and its project saves through
`Property.Root`.

## References kept across updates

A property read from a query is a store, and an update rewrites the objects of
its reference list in place. Code that keeps references past the next update
(a picker's staged selection, `Property.Root`'s pick shown until the source
catches up, a collection row's accepted values) keeps plain copies from
`utils/copy-entity-references.ts`; a kept store object turns into its neighbor
when an earlier item is removed, and the next save then drops a reference the
user never touched.

## Side-panel collections

Property rows use a 4px vertical gap, including inline Tags and the boundary
between regular fields and collection fields.
Keep 16px between populated property lists and the bottom Add property action,
with spacing on the list so empty lists leave no gap above the action.
Keep property names on one line. Collection headers use available space up to
their actions, truncating only the remaining overflow; value rows retain the
shared label column.

Empty panel values use the shared `Property.Empty` icons with “No status,”
“No priority,” “Unassigned,” “No due date,” or “No project” for system fields,
and “Not set” for other fields. Host `getEmptyLabel` overrides apply to single,
multi-value, and inline fields. Empty select values remain clickable to open
their picker; empty text, number, and link values retain inline editing through
an `emptyValue` slot. Boolean toggles and separate collection headers retain
their existing empty-state behavior.

`side-panel/properties/EntityCollectionProperty.tsx` renders non-user, multi-entity
properties. Empty collections show only the property header, with no placeholder
or reserved content area. Their labeled ghost Add button aligns with the shared
value-selector column unless a longer name needs more room. Populated collections use an icon-only ghost Add button
at the right, immediately before the pin action. Both use extra-muted ink until
hovered or keyboard-focused. During compatible app-item drags, the property name
uses accent ink and a tray-arrow drop icon while the row stays compact.
Hovering a populated property highlights its existing item list as the dropzone,
without adding a separate box or shifting items. Empty properties reveal a
full-width dashed dropzone. Both use 300ms transitions with reduced-motion support.
This first pass uses direct hover, not pointer proximity. During app-item drags,
collection Add buttons are hidden with their layout space preserved. Incompatible
or unavailable collections show no rejection feedback. One target covers the
name, values, and dropzone, with bounds refreshed as it resizes.
Drops append a reference using the same entity-type conversion as the picker,
ignore duplicate references and the owning entity's type-and-ID pair, and retain
existing values. Picker saves, drops, chip removal, and row removal share a pending
state only until the save is accepted locally (the bulk save's `onAccepted`:
written to the cache and queued), never until the server commits it: a queued
write can wait minutes behind older ones. The save promise the row hands to
`Property.Root` settles at acceptance too, so an open picker closes then; the
commit and its reread finish in the background. New references appear immediately as
pending chips with an inline spinner until then. Removed references
disappear immediately; a failed save restores the stored values and rereads them
from the server. Accepted edits stay visible until the query
reflects them. Subsequent edits use these accepted values rather than stale query
data. Other values remain visible. Failed saves clear pending additions through
the existing error flow. Pending chips cannot be opened or removed. After a
committed save the row rereads the server only when the cache does not
maintain it (REST-backed or uncached clients). Collection rows
retain their definition identity through query updates so loading state survives
refreshed property objects. Dropped items use the drag label while preview metadata loads.
Read-only, metadata, loading, saving, and open-editor states reject drops.
Add and value edits stay disabled until the initial collection finishes loading.
The accessible loading-status region stays mounted outside the collapsing drop
feedback. Native file uploads are not supported here; the Add action remains
available for keyboard and touch.
Saved-item remove controls overlay the chip's right edge on hover or keyboard
focus and remain visible on touch. They reserve no layout space or change chip
width. Chip backgrounds use `bg-surface` at `Layer depth={3}`.

A saved chip's name opens its item: a contact, company, task, document,
channel, chat, email, folder or project. Document and task chips read their
block from their own preview; the other types open through
`hooks/usePropertyEntityLink.ts`, which `EntityLinkPill` shares: the
mention-link navigation, a new split on Shift, and `openProject` for a project.
A chip never opens the picker: that is the row's Add button, and a chip's
remove control removes that one value. A value the hook has nothing to open
for (a person, a call record, a calendar event, a database row) is plain text.
Viewers who cannot edit still open values.

Collection drop handling and save callbacks stay in the property callers.

The empty dedicated Tags section shows one compact, tag-icon Add tags outline button,
without a separate message, card, title, or description. The existing tag picker
handles the action; read-only sections show “No tags added yet” instead.
Inline Tags property rows retain their compact treatment.

## Side-panel placeholder rows

`EntityPropertiesSection` lists `defaultProperties` placeholders (`pending:`
ids) for definitions the item doesn't carry yet; a fetched row of the same
definition replaces its placeholder, and the first save upserts the real row.
A task's panel (`block-md/component/sidepanel/markdown-panel-rows.ts`)
passes Project, Start Date with start dates on, and Companies and Contacts
for people who can use CRM (`useCanUseCrm`, the gate of the task composer's
Customer / Contact pill); a project's panel (`projects/views/shared/project-workspace-layout.tsx`)
and an email thread's panel (`block-email/component/sidepanel/EmailSidePanelSections.tsx`
via `useCrmRecordPanelRows`) add the same Companies and Contacts rows
(`crm/crm-record-properties.ts`). For everyone else the task, project, email
thread, plain document and file panels pass the two definitions as
`hidePropertyDefinitionIds`, which drops fetched rows too, so a
value set by someone who can use CRM never shows as an unknown record. A placeholder offers
no remove action until it holds a value; removing the set row brings the
placeholder back, and a default row whose last value was removed is that
placeholder again, with nothing to remove on desktop or touch. A Companies or
Contacts row emptied that way also offers no pin, as its placeholder can't be
pinned, unless it is pinned (`unpinnablePlaceholder` on `PropertyRowActions`). Companies and
Contacts placeholders are collection rows, ranked first among them so a row
doesn't move when it is set, and are never pinned by default.
`addPropertyHiddenDefinitionIds` keeps definitions the panel always shows out of
its Add property (the provider's `selectorHiddenDefinitionIds`). The
task panel passes its placeholder list, so a task showing Companies and Contacts
doesn't offer them there, as no selector offers Project or Start Date. The
create dialog still names such a property for a look-alike name, without its
**Use …** button (`hiddenBuiltInIds`).

## Side-panel row actions

Compose `PropertyRowActions.Root`, `.Remove`, and `.Pin` through children, in
that order, so the trash sits left of the pin. When the panel supports an action
a row cannot take, the action renders an empty slot of the same size, keeping
every row's pin in one column. Rows with an add button (multi-value layouts and
collections) wrap the layout in `PropertyRowActions.Provider` and pass `.Remove`
and `.Pin` as the `actionsBeforeAdd` and `actionsAfterAdd` JSX slots, so the row
reads trash, add, pin and the add button sits next to the pin. A collection's
add button stays one element when its first item arrives, because an open picker
is anchored to it. Each collection row owns one saving signal shared with its
collection editor and row actions.

## Side-panel header actions

Pass `renderSection` from `SidePanel.Section` to `EntityPropertiesSection` to
compose its icon-only Add property action directly in the header. The existing
property provider owns the header action and picker; no action portal is used.
Read-only sections and `showAddProperty={false}` omit the action.
