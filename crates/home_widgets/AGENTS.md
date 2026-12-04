# home_widgets

## What it is

Home widgets: the items a person shows live on their own Home, a document of
any kind (an artifact among them) or a database, in their order, with how each
shows (an artifact's scene and props, the widget's last measured height, and
the grid cells desktop Home gives it).
Hosted by `services/document_storage_service` under `/home-widgets`; the web
feature is `apps/web/src/features/home-widgets`.

## Start here

- `src/domain/service.rs`: the use cases (`HomeWidgetsApi` in
  `domain/api.rs`): list what the person can still open, add (at most
  `MAX_HOME_WIDGETS` shown), update settings, remove, reorder.
- `src/domain/models.rs`: `WidgetItem` (which item), `WidgetSettings` (its
  shape checks reuse the artifact manifest's scene and prop rules),
  `WidgetSize` (grid cells, bounded like `home_widgets_grid_size` and the
  web's `core/widget-grid.ts`; change all three together).
- `src/outbound/pg_home_widgets.rs`: `home_widgets`;
  `src/outbound/entity_widget_access.rs`: which items the person can open,
  through `entity_access`.
- `src/inbound/axum_router.rs`: the routes.

## Scope

- Owns: `home_widgets`, the `/home-widgets` routes.
- Not here: what a widget shows → the web app (`features/home-widgets`, and
  `block-artifact` for an artifact's page); access → `crates/entity_access`.

## Recipes

- Show another kind of item: a `WidgetItem` variant and its
  `from_entity` arm → a nullable foreign-key column in a migration (so the
  widget goes with its item), widening `home_widgets_one_item` and the
  generated `item_id` → the list query's join (name, owner, trash) → a
  renderer in `features/home-widgets/views/shared/widget-body.tsx`.

## Checks

- `cargo test -p home_widgets --features inbound,outbound` (`DATABASE_URL`
  set, `SQLX_OFFLINE` unset).

## Gotchas

- Every route refuses scoped credentials, internal callers and programs
  (`person_in_app`): a page or an agent must never put an item on someone's
  Home. Keep it on any route added.
- A settings save (`PATCH`) only updates a stored widget, never adds one: a
  late height save must not bring back a removed widget.
- A widget whose access ended stays stored and hidden; a failed access check
  fails the list rather than hiding widgets (`EntityWidgetAccess`).
- Stored rows per person stay within what the list reads
  (`MAX_STORED_HOME_WIDGETS`), so every widget can be found to remove; adds
  take a per-person advisory lock to keep that.
