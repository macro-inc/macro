# Saved views: reusable storage, Tasks, Projects and Email

**Status:** Approved design, implemented on the task-saved-views branch. The
starting point below describes the code before this change; rollout requires
the additive migrations and backend GraphQL schema before the frontend.

## Goal and scope

A saved view is a named, reusable filter definition. Opening it queries live
entities using the current viewer's access, rather than restoring a snapshot of
results. The backend and CRUD client are reusable; the first UI consumer is the
main Tasks screen.

### Agreed behavior

| Concern | Decision |
| --- | --- |
| Ownership | Personal by default; one creator owns the view. |
| Sharing | An optional team share makes the definition discoverable to current teammates. |
| Item access | Sharing never grants access to matching entities. |
| Management | Only the owner can rename, update, delete, share, or unshare. |
| Relative people | “Me” means the current viewer; explicitly selected people remain fixed. |
| Contents | Filters, selected layout, grouping, and ordered sorting, including implicit person conditions. No search text or scroll state. |
| Editing | Explicit Save changes, Reset, and Duplicate. |
| Navigation | Existing saved-view edits reset on leaving. Dirty new drafts ask Discard or Keep editing; clean new drafts leave without prompting. |
| Creation | The final Create view row below built-in and saved views starts an unsaved view; mobile also captures changed filters, layout, grouping, or sort in the filter drawer. |
| Capture | Save view appears left of Filters on desktop and in the mobile overlay banner when filters, layout, grouping, or sort differ from built-in tab defaults. |
| Mobile | Shared Tasks sidebar opened by the hamburger; the filter drawer owns save/create/reset actions. |
| Initial surfaces | Main Tasks only; not project or CRM embedded task lists. |
| Owner departure | Team sharing stops while the owner is absent and resumes if they rejoin the shared team. |

No default-view selection, individual recipients, public links, new task
filter categories, or CRM migration are included. Lists have a personal order
(see Persistence); Email uses it, Tasks keeps creation order until it adds a
reorder control.
In particular, the current Tasks implementation has no due-date filter;
this feature does not add one.

## Starting point before this change

- [`saved_views`](../../crates/databases/saved_views/AGENTS.md) already stores `id`,
  `user_id`, `name`, arbitrary JSON `config`, and timestamps in `saved_view`.
  Configuration is explicitly consumer-owned.
- [Its PostgreSQL adapter](../../crates/databases/saved_views/outbound/src/pgsql.rs) previously
  implemented personal CRUD with shallow-merge PATCH. Ownership checks lived in
  the [DSS REST adapter](../../services/document_storage_service/src/api/saved_views.rs).
  This change moves policy into the domain service and adds GraphQL operations.
- [CRM personal views](../../apps/web/src/features/crm/queries/saved-views.ts)
  use this storage. CRM team views instead live in team CRM settings, and CRM
  share links encode configuration snapshots. Preserve those existing contracts.
- [Tasks state](../../apps/web/src/features/tasks-view/types.ts) mixes filters
  with presentation and navigation state. Do not persist that entire object.
- [Task query construction](../../apps/web/src/features/tasks-view/queries/task-query.ts)
  and [client predicates](../../apps/web/src/features/tasks-view/filters/task-predicates.ts)
  both apply tab scope and facets. My Tasks adds a viewer-relative assignee
  condition; Created by me adds a viewer-relative creator condition. All Tasks
  does not add a team-ID restriction.
- [Tags](../../apps/web/src/features/soup/filters/facets/tag-facet.ts) currently
  require loaded tag metadata to resolve an option to its property definition.
  An unresolved tag stops filtering today. Saved views must not inherit that
  silent broadening behavior.

## Architecture

```text
Tasks UI
  -> Tasks filter-definition adapter
  -> reusable saved-view queries and mutation hooks
  -> generated GraphQL client
  -> GraphQL saved-view adapter
  -> saved_views domain service
       -> saved-view storage port
       -> Teams membership port

Opening a definition
  -> Tasks filter-definition adapter
  -> existing Task query builder and client predicates
  -> existing GraphQL Soup queries and authorized entity sources
```

The saved-view service manages definitions, not result sets. It does not become
another search service or execute a second filter language. Saved views are not
new Soup entities and do not need app-wide favorites, properties, or document
sharing machinery.

Refactor the existing `saved_views` crate in place into domain models, ports,
service, and PostgreSQL adapter. Put authorization and write policy in the
service. Both the existing REST adapter and a new GraphQL adapter call it.
Transport handlers must not retain independent owner or membership policy.

Keep separate create, update, and delete mutation hooks in `features/saved-views`.
Keep `useSavedViews` (paginated list) and `useSavedView` (single definition)
independent and compose them in the host. Read and mutation hooks resolve the
shared GraphQL client reactively; callers supply feature inputs, not clients.
The shared draft primitive owns confirmed definition snapshots, dirty state,
retained edits, and revision-aware reconciliation. Task and Project adapters own
their codecs, defaults, diagnostics, and application to feature settings.
Reset discards local edits and applies the latest authorized definition, including
revisions received while editing. Saves use the revision of the displayed
baseline, not a newer revision whose settings have not been applied.
The Tasks host owns navigation and account/task lifecycle. Task actions capture the host request scope before
writing or reloading, reject stale completions, and explicitly select created
views. Mutation dialogs receive a refresh callback, not both query sources.
Compose the list through compound components and reuse styled menu items across
desktop menus and touch sheets. Tasks and Projects append saved-view rows directly
below their built-in views, with a final Create view row even when no saved views
exist or reads are loading or failed. No separate saved-view heading or empty-state
card interrupts either list. Isolate the Create view keyboard scope from list
shortcuts. Changes from the built-in settings expose creation in the filter
drawer's overlay banner above the footer and existing-view save/reset actions at
its footer's right. Every creation entry point starts a fresh, selected draft at
the end of its consumer's list, including capture and duplication. The shared
creation primitive owns identity and append ordering, separate from confirmed
revision reconciliation. Saving replaces that row with the confirmed record;
discard removes it. Closing only the naming dialog retains the draft and its
name, sharing, and settings. Draft rows never enter the query cache.
Use the split router's before-leave handler and the existing Discard/Keep editing
confirmation before in-app navigation from a dirty new draft, including item
navigation and pane/tab closure. Browser close or
reload uses native beforeunload confirmation. Existing saved views and clean new
drafts do not prompt. Mutation dialogs and the route-owned leave host reuse the
same create mutation and draft identity.
Edit combines the name and team-sharing checkbox in the same responsive form.
Edit and delete dialog titles identify the saved view by name, wrapping long names.
Keep sharing guidance in the adjacent info control, available on hover, keyboard
activation, and tap.
Duplication reuses creation with a prefilled private copy. Keep Task filters, summaries, drafts,
navigation, and rendering in `features/tasks-view`; do not make the generic
feature import Tasks or CRM components.

## Stored filter contract

### Generic resource

Keep the existing JSON `config` column. New consumers use a versioned envelope:

- `kind`: a stable consumer identifier, initially `tasks`.
- `version`: the consumer's definition version, initially `1` for Tasks.
- `filters`: that consumer's declarative filter definition.
- Task-specific `layout`, `groupBy`, and `sort`: selected layout, grouping, and ordered sort fields/directions.

The backend validates generic write bounds and stores the configuration without
interpreting Task fields. It can filter lists by `config.kind`. The consumer owns
a versioned reader that applies supported Task filters and reports skipped conditions.
Existing CRM configurations do not gain mandatory new fields or undergo a rewrite.

This intentionally stores a consumer-owned definition rather than a fully
compiled Soup AST. A compiled AST bakes in the current user, requires reverse
parsing to restore editable controls, and couples persisted definitions to query
transport details. Reuse the existing compiler at execution time instead.

### Project definition v1

Projects use `kind: "projects"`, `version: 1`, a viewer-relative `scope` (`all`,
`assigned-to-me`, or `created-by-me`), and `settings` containing layout, status,
priority, assigned-to-me refinement, due-date bounds, sort, and grouping. The
existing GraphQL saved-view API accepts this consumer kind without backend or
schema changes. Project views reuse shared queries, dialogs, menu/list components,
and draft reconciliation rather than creating another persistence API.

Project views appear directly below the built-in project scopes in the Tasks
sidebar's Projects section, ending with Create view. The same sidebar opens from
the touch hamburger button; Projects has no separate dock destination, header
PillTabs, or saved-view selector.
Search and filter actions sit on the right of the header. Search and scroll stay local, temporary
settings stay out of entry snapshots, and phone List fallback preserves stored
Gantt layout. Unsupported project definitions display an error instead of quietly
broadening the result set. Sharing controls definition discovery only; every
project read retains its existing authorization.

### Task definition v1

The proposed shape below uses explanatory UUID placeholders, not real IDs:

```json
{
  "kind": "tasks",
  "version": 1,
  "layout": "board",
  "groupBy": "priority",
  "sort": [{ "id": "updated_at", "reversed": false }],
  "columns": [
    { "id": "assignees", "width": 160 },
    { "id": "property:<property-definition-uuid>" }
  ],
  "filters": {
    "statusOptionIds": ["<in-progress-option-uuid>"],
    "priorityOptionIds": [],
    "projectIds": ["<project-uuid>"],
    "assignees": [{ "type": "viewer" }],
    "creators": [{ "type": "user", "id": "macro|example@example.com" }],
    "tags": [{
      "propertyDefinitionId": "<tag-property-uuid>",
      "optionId": "<tag-option-uuid>"
    }]
  }
}
```

- Save My Tasks by adding a viewer reference to Assignee; save Created by me by
  adding one to Created by. All Tasks adds neither. There is no separate Scope
  control or persisted scope field.
- Person references are either `{ "type": "viewer" }` or
  `{ "type": "user", "id": "..." }`. The picker distinguishes the relative
  **Me** option from a fixed person. Its tooltip reads “Matches whoever opens this
  saved view.” Do not replace every occurrence of the creator's ID with a viewer token.
- Within each facet, values are alternatives (OR). Different facets combine
  with AND. An empty facet adds no restriction.
- Persist stable status and priority option IDs, not display labels. Persist
  both tag IDs so inaccessible or deleted tag metadata cannot erase a clause.
- Persist Project selections as optional `projectIds`, never project names. Missing
  or empty `projectIds` adds no restriction, preserving existing v1 definitions.
  Unavailable project metadata does not remove a selected ID or its predicate.
- Capture the actual open-status selection when present. Do not depend on
  whatever default statuses a future client chooses.
- Capturing My Tasks with an additional assignee uses normal OR matching: tasks
  assigned to either person. Created by me follows the same rule for creators.
- Accept only this final definition format. Earlier experimental Scope-based
  configurations are not deployed contracts and have no upgrade path.

Materialization always uses the All Tasks tab and restores every restriction as
an editable facet. Viewer references resolve at query time. The same definition
must feed list, board, Gantt, client predicates, and temporary text-search
requests. Search text is not saved, but search results must satisfy every saved
filter. In particular, search must use stored tag bindings rather than silently
dropping tags absent from the viewer's metadata. If a search backend cannot
express a condition, block that search with an explicit unsupported state;
never run it with fewer conditions. Layout, grouping, and sort changes dirty the
saved definition and participate in Save changes, Reset, and Duplicate. Missing
layout, grouping, and sort use List, Priority, and updated-at descending defaults.
Unsupported layouts fall back to List; unsupported grouping falls back to Priority;
unsupported sort entries are skipped, preserving supported order,
with updated-at descending used when no supported sort remains. Mobile and
feature-flag fallbacks never replace the raw selected layout on save.

Task layouts are `list`, `board`, `gantt`, and `tree`. Tree nests each subtask
under its parent task and is a saved layout like the others. With the
`enable-task-tree` flag off or still loading, and on touch, a saved Tree view
renders List and keeps `tree` as its stored layout. Which tasks are collapsed
in the tree is not part of the definition.

`columns` is the optional column layout of the List and Tree layouts
(`enable-task-columns`): the shown columns, left to right, each with an optional
`width` in CSS pixels (48 to 960; a column's own least and greatest widths
clamp it further when drawn and when resized). A column that is not listed is hidden. Ids
are `dueDate`, `initiative`, `assignees`, `timestamp`, `createdBy`, and
`property:<property definition id>`; at most 40, none twice. Write `columns`
only when the list has a set layout, so a definition that never changed its
columns keeps its bytes. A missing `columns` shows the default columns. An id
the viewer has no column for stays stored and is not drawn. A malformed
`columns` is skipped as a view setting and the rest of the definition applies.
A changed layout dirties the definition like layout, grouping, and sort.

A selected saved view and a new view draft use their own layout. Every other
task list uses the device's layout: one per person, kept in local storage, and
shared by the built-in tabs and the embedded task lists. A blank new view
starts with a copy of the device's layout. A client from before `columns`
reads it as an unsupported field and shows the banner on that view.

Apply supported conditions immediately, omitting unsupported or malformed entries
and conflicting tag bindings. Show a danger-colored banner above the results that
identifies skipped filters or view settings without an additional description. If no supported
conditions remain, show the unfiltered All Tasks list, including closed tasks;
unknown formats also show this list with the banner. Keep missing or unauthorized
definitions in the unavailable state, without executing task queries.

Reading never modifies the stored definition and never starts a recovery workflow.
Ordinary Save changes is disabled while any unsupported or invalid setting
remains, preventing an older reader from overwriting settings it cannot represent.
Edit preserves the raw configuration; Duplicate warns before omitting
unsupported settings. Only explicit Remove & save replaces the original with
supported settings. Missing person or tag labels retain their exact filter IDs
because these conditions remain executable. A missing authenticated viewer blocks relative-filter execution.

For dirty-state comparison, deduplicate and order set-valued filters. Reordering
a selection alone is not a change. One Task codec owns capture, validation,
materialization, and comparison; do not store both facets and an independently
editable compiled AST.

### Client-version safety

Keep additions independently readable within a compatible definition version.
Older guarded clients apply known settings and show a warning for unknown fields.
Revision checks prevent stale writes, but do not prove a client understands every
field. Do not rely on them for schema compatibility. Before enabling a breaking
format or new settings for already-shipped clients without this write guard,
require a backend write-version check or update those clients first; the generic
backend currently stores opaque JSON and does not enforce reader capabilities.

## Appearance

Saved definitions share the entity-appearance icon and color contract, stored outside their consumer-owned filter configuration. Only the owner can change appearance. Everyone who can read a shared definition sees its appearance, including when `enableEntityAppearance` is off; that flag gates editing only. Without an override, rows and breadcrumbs retain the bookmark default. Sidebar and header action menus reuse the desktop embedded picker and touch sheet. Each selection saves immediately without changing filters, the configuration revision, or content timestamps. Creation accepts optional initial appearance so duplication copies it atomically; blank creation keeps the defaults.

## Ownership, sharing, and lifecycle

A caller can read a definition when they own it, or when its effective team share
is valid and they currently belong to that team. Only the owner can write it.
The server derives the owner from the authenticated request, never from input.
Enabling sharing requires the owner to belong to the selected team. A viewer can
save a personal copy of another person's shared definition.

Every result query still uses the viewer's existing entity permissions. A shared
All Tasks view can include the viewer's private tasks; team sharing controls who
can open the definition, not which entities it selects.

### Sharing follows current membership

A share stores only a nullable `shared_team_id`. Both its owner and its viewer
must currently belong to that team. Owner-only writes and item permissions remain
independent of this visibility check.

Leaving immediately makes the share ineffective; rejoining the same team restores
it. A failed membership removal that restores membership has the same effect.
This follows the existing current-membership sharing pattern, replacing the
earlier proposed permanent-revocation policy. It needs no membership-lifetime
column or changes to Teams' join, removal, or compensation flows.

Unsharing explicitly clears `shared_team_id`. A deleted team makes the view
private, not deleted. When an owner is absent, API responses hide the ineffective
share without clearing the stored team association.

The Teams-owned `TeamRepository` supplies authoritative current memberships:
reuse `get_user_teams` to narrow the views fetched for access checks and
`get_all_team_members` for each distinct team through the saved-view membership
adapter. The saved-view domain checks that each view's owner and viewer are both
in that team's member list, including team owners. Saved-view storage owns
definition persistence. Do not query or mutate `team_user` directly from GraphQL
resolvers or saved-view storage. Listing fetches batches with
`list_views_for_access_check`, applies visibility before its public pagination
limit, and fetches one member list per team in each batch, not per view. Recheck
previously collected views on later batches; the initial team list only narrows
the views fetched for access checks.

## Persistence and GraphQL

Each viewer's order is personal: `saved_view_position` holds a position per
viewer and visible view, outside the definition and its revision, so a viewer
can also place teammates' shared views. Lists return placed views first, then
the rest by creation time and ID; the cursor carries all three.
`reorderSavedViews(kind, ids)` replaces that kind's order whole for the
authenticated viewer (views left out become unplaced), accepts only views the
viewer can currently see, and returns them in the new order. Repeating it is
harmless.

Add an internal integer revision, starting at one, to `saved_view`. All writes,
including existing REST writes, advance it. Add owner and shared-team indexes
with stable created-time/ID ordering; keep optional kind filtering without
speculative kind-specific indexes. Existing rows remain private and retain their
configuration. Consolidate unpublished migrations into the minimum safe final
set, retaining separate concurrent-index statements and lock timeouts.

Expose reads under the authenticated `user`, following the
[GraphQL field guide](../guides/add-graphql-field.md):

| Operation | Contract |
| --- | --- |
| `user.savedViews` | Visible owned and shared definitions; optional kind filter and bounded cursor pagination. |
| `user.savedView(id)` | An authorized definition, or not found. |
| `createSavedView` | Stable client-generated ID, name, config, and optional team share; private by default. |
| `updateSavedView` | ID, expected revision, and optional name, replacement config, or explicit sharing change. |
| `deleteSavedView` | ID and expected revision; returns the deleted ID. |
| `reorderSavedViews` | Kind and ordered IDs; sets the viewer's order and returns the views. |

The SDK reaches the same domain service through REST routes under
`/saved_views/definitions` in document storage, as email drafts and filters
are reached by both transports: `GET` (kind, `first`, `after`), `POST`, `GET`,
`PATCH` and `DELETE` (with `expectedRevision`) on `/{id}`, and `PUT /order`.
Their cursors use the GraphQL encoding. The legacy `/saved_views` routes keep
serving CRM's personal views unchanged.

The normalized output object has `id: ID!`, owner ID, name, config, effective
shared team ID, revision, and timestamps. Generate the GraphQL envelope types and
SDL; the frontend-owned JSON schema is not a second handwritten GraphQL DTO.

Updates distinguish omission from clearing. Omitted fields stay unchanged;
private sharing is explicit. A submitted config replaces the whole definition.
Retain legacy REST shallow-merge behavior through an explicit domain update
operation, rather than changing CRM's existing PATCH semantics.

Stale revisions return a terminal conflict and preserve the newer record. Keep
the draft so the user can reload or save a separate copy. Retried creation with
the same owned ID returns the existing resource without overwriting it; retried
deletion of an absent ID is harmless. A permanent ID-only tombstone prevents a
late create retry from resurrecting a deleted view. Keep physical deletion so
older REST readers still see absence, not an empty soft-deleted row. Serialize
create/delete in upgraded writers with the same per-ID transaction lock. The
deletion trigger captures old REST deletes and account cascades without taking
that advisory lock after its row lock. Creation rechecks tombstones after INSERT
and rolls back if a legacy deletion committed while INSERT waited. Tombstones
contain no names, filters, or owner foreign key, and must not be purged. GraphQL
permission, conflict, and validation errors must not become transport retries
that block the mutation queue.

Return authoritative records from create/update and the deleted identity from
delete. Reconcile affected collection membership in the shared GraphQL cache;
normalizing a record alone does not insert or remove connection edges. Preserve
cursor-page boundaries when inserting, removing, or moving a record between
kind-filtered collections, including when the first page is full. Do not
optimistically invent sharing permission. Use the established live-query and
mutation-policy machinery, not a second TanStack persistence path for Tasks.

Mutation responses use primary-backed data. Membership evidence also requires
authoritative reads, not a stale replica or browser cache. Revalidate collections
on opening/foregrounding the surface and after a gateway reconnect. Writes made
outside the open page (an agent's program, the SDK, another tab) reach it as a
bare `saved_views_changed` connection-gateway push with the changed `kind`, sent
after commit to the author and to members of the teams the views were shared
with before or after the change; readers of that kind, or of every kind when it
is `null`, re-read. No definition travels in the push. Legacy CRM writes send
none. Every server operation still checks current access, irrespective of cached
UI state.

## UI and navigation

### Desktop

Add a **Saved views** section to `TasksSidebar`, after the built-in navigation.
Keep the heading and its accessible, icon-only `+` available when the section is
empty, collapsed, loading, or in an error state. Rows show the name, active state,
and a team-sharing indicator where applicable. Use the existing sidebar and
control primitives.

The desktop main pane displays the selected view's bookmark icon before its name
and its unframed ghost overflow button immediately after it, plus the normal Task
controls.
Provide matching Task and Project sidebar context/overflow and selected-view
menus with Rename, Duplicate, and confirmed Delete. Their row overflow trigger
is a 24px ghost circle; set its dropdown size and variant explicitly.
Wrap menu items in the existing padded groups. Non-owners get only actions they
can perform; backend enforcement remains authoritative. Edit updates the name
and sharing together, preserving temporary filters, layout, grouping, and sort without saving
them. Create and Edit use the same 600px-wide dialog, capped to the viewport;
unchanged sharing is omitted from updates.

On desktop, show **Save view** immediately left of Filters when filters, layout,
grouping, or sort differ from the built-in tab defaults. It captures structured
filters, implicit person conditions, layout, grouping, and ordered sorting,
excluding search. Show a short reminder when search is active so the saved definition is
not mistaken for the visible search results.

### Drafts and explicit saving

- The desktop sidebar's `+` starts a transient New view with no person
  restrictions and the normal open-status filters. Nothing is persisted until
  Save view succeeds.
- Reuse the Task filter controls to configure it. Saving prefills the name with
  New view and offers optional team sharing. Closing the naming dialog retains
  its draft; Discard removes it, and leaving a dirty new draft asks first.
- Opening a saved view replaces the prior filter scope rather than intersecting
  with the previously selected built-in tab. Clear unrelated text search.
- Changes show Save changes and Reset for the owner. All viewers can Duplicate
  with a prefilled “(copy)” name; copies are private unless explicitly shared.
  Duplicating the selected view includes temporary filters, layout, grouping, and sort;
  duplicating another sidebar view uses that view's saved definition. Other viewers cannot overwrite
  the shared definition.
- Only a confirmed write updates the saved baseline. Failures keep the draft and
  its inputs. Leaving an existing saved view discards temporary settings; leaving
  a dirty new view waits for Discard or Keep editing.
- Task-detail navigation and its return breadcrumb retain the originating saved
  view identity, but do not persist an unsaved filter draft. Scope async results
  to the account, selected view, and revision before installing them. A confirmed
  deletion also exits its target if the same account selected it during the request.

### Mobile

Tasks and Projects share the sidebar opened by the hamburger button on touch.
Saved views follow their consumer's built-in views, with Create view last.
Neither collection adds a saved-view picker or project tabs to the
header. Search and filters stay on the right, and mobile retains its list fallback.

Show a filled Save view button with a leading bookmark icon in a borderless,
edge-to-edge info banner overlaying filter content immediately above the footer
only when filters, layout, grouping, or sort differ from the built-in tab defaults.
Base settings and search alone do not show the banner.
Keep the banner fixed while content scrolls behind it, with a drawer-colored
backing and enough scroll clearance to expose the last controls. Use the unpunctuated copy “Save these filters as a view”.
An unsaved view also has Cancel whenever its changed settings show the banner.
For an existing saved view, show a filled Save changes button and a secondary Reset
at the footer's right, opposite Clear all, while settings are dirty. Keep these
actions available when all filters are cleared or only sorting changes. Preserve
the stored desktop layout.

Provide management through long-press options sheets on touch and hover/focus
overflow buttons or context menus on desktop. Reuse the same permission-aware
actions and existing dialogs for naming, sharing, conflicts, and deletion.
Finish sheet closure before opening dialogs, retain focus return, and discard
queued actions when the account changes. Saving
from the filter drawer closes it before opening the name dialog. Cancel or Escape
reopens the current filters only if the navigation scope is unchanged; a confirmed
creation selects the new view without reopening the drawer. No hover-only controls
or desktop-only management actions.

### URLs and unavailable views

Extend the Tasks route/search codec with a stable `savedView` ID, for example
`/app/component/tasks?savedView=<uuid>`. Links identify the stored definition;
they do not serialize filters or bypass sharing. A private link stays private.
Preserve the normal Task-detail route composition and split behavior.

A missing, deleted, unshared, or inaccessible view shows an unavailable state
with a return-to-Tasks action. Do not fall back to All Tasks under the saved
view's name. A list failure retains already loaded rows with a retry action.
Unsupported or malformed filter conditions are skipped with the danger banner;
if none apply, show unfiltered tasks. Duplication warns before saving a copy that
omits these conditions and leaves the original unchanged.
Keep the banner concise: name skipped filters and view settings without a description.
Owners can explicitly choose **Remove & save** at its right edge.
This revision-checked update keeps supported stored conditions, layout, grouping, sort, and
sharing unchanged; it does not save temporary edits. Failed writes retain the
warning and stored definition, and conflicts offer a reload. Only a confirmed update clears the warning.

## Delivery and review boundaries

Implement in focused slices, with behavior checks alongside each slice:

1. Versioned Task definition codec and generic saved-view domain/storage design;
   additive team-sharing and revision migrations with current-membership checks.
2. GraphQL adapter, viewer reads, service wiring, generated contracts, and mutation
   cache policy. Preserve existing REST/CRM behavior.
3. Reusable frontend queries/mutations, Task-owned drafts, and the main Tasks desktop/mobile integration.
   Keep project and CRM embedded Task consumers unchanged.
4. Update the Tasks agent guide and affected crate guidance; exercise permissions,
   multiple viewers, revision conflicts, missing filters, and navigation in the
   local app before rollout.

Deploy the additive database changes and upgrade all backend writers before
enabling the frontend consumer, so concurrent REST writes advance revisions.
Do not add a REST fallback when the new schema is unavailable. Reuse existing
tracing across writes and filter loading without logging names, configuration
contents, or person identifiers.

### Points for design review

- Consumer-owned, versioned filter definitions are recommended over storing a
  compiled Soup AST or the entire Task view state.
- Team visibility follows current owner and viewer membership, matching existing
  sharing patterns rather than introducing membership lifetimes.
- Cross-client changes revalidate on a bare gateway push rather than through a
  GraphQL subscription that carries definitions.
- No existing CRM views are migrated or reinterpreted in this feature.

## Email consumer

Email is the second consumer (`kind: "email"`, `version: 1`). Its definition is consumer-owned like Tasks':

```json
{
  "kind": "email",
  "version": 1,
  "filters": {
    "inboxIds": ["<inbox-uuid>"],
    "importance": "signal",
    "participants": [{ "type": "address", "email": "person@example.com" }, { "type": "domain", "domain": "example.com" }],
    "participantFields": ["from", "to", "cc"],
    "subject": ["FYI"],
    "receivedWithinDays": 7,
    "starred": false,
    "read": "unread",
    "done": "not-done",
    "attachments": ["attachment-pdf"],
    "calendarInvite": false,
    "tags": [{ "propertyDefinitionId": "<uuid>", "optionId": "<uuid>" }]
  }
}
```

- Empty `inboxIds` means every inbox; an inbox no longer linked matches nothing
  rather than widening. People are fixed addresses or domains; email views have
  no viewer-relative “Me”, so someone who wants their own mail adds their own
  address. The builder picks people and companies in one field, listing
  companies (the team's CRM companies, then the viewer's contact domains)
  before people; people, subject, tags and labels show first, and the other conditions sit
  under Advanced settings. Email views are private (no team sharing), so their menus
  omit Copy link. `receivedWithinDays` resolves to a day boundary so the
  query stays stable while open.
- Values within one condition are alternatives; conditions all apply, as in
  Tasks. Shared threads are excluded, like Signal and Noise.
- Opening a view selects All and restores every condition into the Filters
  controls, which hold everything the builder can set. A saveable tab is a
  built-in view: it starts from its own restrictions as editable filters, keeps
  its own query while they stand, lists mail as a view once they change, and
  offers Save view whenever its filters differ from its own. Dirty state, Save changes,
  Reset, skipped-setting diagnostics and the unavailable state follow the Task
  rules above. Leaving returns to the tab and inboxes the view was opened from.
- The definition compiles into the existing Soup `ef` filter at execution time
  (balanced OR trees, GraphQL transport). Subject and attachment-kind literals
  were added to that filter for this consumer. Text search keeps only hits the
  view's own predicate admits, as alias filters do.
- Sidebar rows show an unread dot from each view's first unread page (presence,
  never a count) and drag to reorder on desktop. On phones and tablets the
  sidebar sheet offers Move up and Move down in each row's menu when there's
  a view in that direction.
- Subject keywords read the per-inbox trigram index
  `idx_email_messages_link_subject_trgm` and check message visibility only for
  the threads a page needs, so a page costs about the same for rare and common
  words.
- Rollout: apply the `saved_view_position`, attachment-flag and subject-index
  migrations (the index builds concurrently on `email_messages`), deploy the
  backend (reorder mutation, `Subject` and `Attachment` literals),
  and run `email_service`'s `backfill_attachment_flags` before turning on the
  flag. Saved views and Mail's Inbox and All mail tabs send the attachment-kind
  filter, so both miss threads stored before the flags until the backfill has
  run.
