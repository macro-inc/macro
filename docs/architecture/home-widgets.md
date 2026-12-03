# Home widgets

A person shows the documents (artifacts among them) and databases they can
open live on their own Home, as widgets. The server keeps which items, their
order and how each shows; the web app draws each by its kind.

## Server

`crates/home_widgets`, hosted by the document storage service under
`/home-widgets`.

- **Table.** `home_widgets (user_id, document_id, database_id, item_id,
  position, scene, props, height, grid_columns, grid_rows, added_at)`. Exactly one of `document_id`
  (`"Document"`) and `database_id` (`database_entities`) names the item, each
  a foreign key with `ON DELETE CASCADE`, so a widget goes with its item and
  its person. `item_id` is generated from whichever is set; the primary key is
  `(user_id, item_id)`. `scene` and `props` are an artifact's (as a document
  embed keeps them); `height` is the widget's last measured height, so Home
  reserves its slot while it loads. `grid_columns` and `grid_rows` are the
  cells desktop Home's grid gives it, both or neither (1 to 4 columns, 2 to
  12 rows, `WidgetSize`); neither until the person resizes it. Replaces `artifact_home_widgets`, whose
  rows the migration copies; that table stays until no deployed code reads it.
- **Personal.** Every route is for a person in the app (`person_in_app`): a
  scoped credential, an agent run, an internal caller and any program are
  refused, so nothing puts an item on someone's Home but their own click, and
  nothing sets widgets for a team.
- **Who sees which.** The list joins each widget's item for its name, owner
  and file type, leaves out items in the trash, and shows only those the
  person can still open (`entity_access`'s `get_entity_permissions`, one batch
  for documents), at most 6 (`MAX_HOME_WIDGETS`). A widget whose access ended
  stays stored and comes back with access; an access check that fails fails
  the list rather than hiding widgets. At most 32 rows are kept per person,
  within what the list reads, so every widget can be found to remove.
- **Adding** needs view on the item (`EntityBodyAccessLevelExtractor`); Home
  shows documents and databases only. Changing settings, reordering and
  removing need none, since the widget is the person's own. A settings save
  never adds a widget back: it answers 404 once the widget is gone.

| Route | Needs | Does |
| --- | --- | --- |
| `GET /home-widgets` | a person in the app | The caller's widgets of items they can still open, in order, each with its kind, name, owner, file type and settings. |
| `POST /home-widgets` | view, a person in the app | Add the body's `entityType` (`document` or `database`) and `entityId` last on the caller's Home with its settings; at most 6, 409 past it; adding one already there changes nothing. 204. |
| `PATCH /home-widgets/{item_id}` | a person in the app | Replace the settings of the caller's widget (scene, props, height, grid `size`); 404 when there is none. 204. |
| `DELETE /home-widgets/{item_id}` | a person in the app | Remove it from the caller's Home. 204. |
| `PUT /home-widgets/order` | a person in the app | Put the caller's widgets in the order given; any not named follow. 204. |

## Web app

`apps/web/src/features/home-widgets`.

- **What each shows** (`core/home-widgets.ts` `widgetView`,
  `views/shared/widget-body.tsx`): an artifact as its live page
  (`block-artifact`'s `HomeWidgetPage`, through `ArtifactSurface
  host="embed"`, as tall as its content up to the view's limit, its scene and
  props held to what the current version declares); a database as its table
  (`DocumentDatabase`, as a Markdown embed shows it); a note or canvas live in
  its editor (`EmbeddedBlock`, the isolated panel a canvas embeds a document
  in), which takes the keyboard while focused; any other document as its
  preview card (`DocumentPreviewContent`). Each kind's code loads only when a
  widget of that kind shows.
- **Desktop.** Under Home's composer, after Today and the priorities
  (`views/home-widgets.tsx`, from `HomeChatStart`), on a four-column grid
  (`core/widget-grid.ts`) that breaks out of the composer's 720px column to
  the pane's width (up to 1200px), centred on it, measured from the pane: each widget in its own `HomeSectionBoundary`, a
  header with the name, the owner when it is someone else's (with **Remix to
  keep your own copy** for an artifact), Open (in the focused split, a new
  one with Shift) and a menu to move, reset or remove it, then the item. The
  grid's rows are an 8px unit: a widget the person sized spans whole 56px
  rows, and one they haven't spans two of the four columns (two to a row) at
  its measured height, up to 480px of item, so sizes pack without holes from
  rounding. The header drags
  the widget (`solid-dnd` through `components/drag-drop`'s `createReorder`,
  landing before or after the widget nearest the pointer, saved with the
  order route); the item's corner resizes it in whole cells by pointer or
  arrow keys, never past the grid's right edge from the column it starts in,
  saved with the settings route. While either runs, live pages take no
  pointer, so a frame can't swallow the moves. **Add widget** follows them
  and picks a document or database (`EntityPickerDialog`).
- **Touch.** Touch Home is the Notifications list: a compact **Widgets**
  section heads its first tab (`views/mobile/home-widgets.tsx`), folded or
  not as the person last left it. Widgets take no input and stop at 240px; a
  tap opens the item. Adding and removing go through the title menu.
- **Adding.** Always the person's click: **Add to Home** in an item's title
  menu (`SplitFileMenu`, through `makeHomeWidgetAction`; a database page's own
  menu on desktop), and Add widget. An artifact goes through its own flow
  (`block-artifact/views/shared/add-to-home.ts`): its title menu adds it with
  the scene the block shows, it asks for the props the version declares, and
  one from the team gallery that someone else owns is remixed first. The
  title menu's entry leaves artifacts to their header, which keeps the
  artifact runtime out of the menu that loads with the app.
- **Loading.** Nothing is read or mounted until Home has painted and the
  browser is idle (`createIdleStart`). An artifact page whose view is
  refused, or which isn't ready within 8 seconds, collapses to one line,
  "Couldn't load <name> · Remove"; the other kinds show their own loading and
  error states. Home never goes blank for a widget.
- **Availability.** Widgets and their add actions show where artifacts are on
  and in the web app (`useHomeWidgetsAvailable`). The native navigation
  plugin allows only the app's own origins, and WebKit asks it about iframes
  too, so on iOS an artifact's frame is cancelled and opened in Safari.

## Telemetry

`home.widgets` (stored, shown), `home.widget.add` (item type and id, whether
it was added), `.update`, `.remove` and `.reorder` (count) on the server. In
the web app, `home.widgets` covers loading the list (`home.widgets.list`) and
every widget's `home.widget` flow (item type and id); an artifact page's
`artifact.view` and `artifact.frame` phases join it. Adding one is a
`home.widget.add` interaction (an artifact's is `artifact.home_widget.add`,
which its remix and add requests join), Open a `home.widget.open`
interaction, a resize a `home.widget.resize` interaction (its columns and
rows; the settings request joins it), and a drag or menu move a
`home.widget.reorder` interaction.
