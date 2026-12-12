# Database entity property columns

Live-synced, read-through columns that project a property from an entity
referenced by another column on the same table.

## Problem and example

A database table often references workspace entities—Documents, Tasks, Projects
(`Initiative`), Companies, or Contacts—in one or more single-entity columns.
Users need properties of those entities (such as a custom `Role` select
property on Documents) visible, filterable, and sortable directly in the table,
staying automatically in sync whenever the underlying entity changes.

Example: a review tracker table has two `Documents` columns—`Spec Doc` and
`Review Doc`—and Documents have a custom `Role` select property:

| Row | Spec Doc | Spec Role (`Spec Doc → Role`) | Review Doc | Review Role (`Review Doc → Role`) |
| --- | --- | --- | --- | --- |
| 1 | `RFC-12` | `Author` | `Audit-12` | `Reviewer` |
| 2 | `RFC-14` | `Owner` | `Secret-14` *(Alice only)* | *(Alice: `Confidential`, Bob: blank)* |

Both projected columns stay live-synced with their referenced documents,
coexist independently on the same table without key collisions, and enforce
per-viewer access on both the referenced entity and the target property
definition.

## Data model

`database_columns` enforces `UNIQUE (table_id, property_definition_id)`, and
cells in `GraphqlSoupDatabaseRow.properties`, `database_sql_engine`, and
`PgViewRows` are all keyed by `property_definition_id`. Because two columns on
the same table (`Spec Doc → Role` and `Review Doc → Role`) can project the same
underlying `Role` definition—or sit alongside `Role` directly—they cannot share
`database_columns.property_definition_id = role_def_id`.

Following the same pattern as `ColumnConfig::Derived` formulas, each
`EntityProperty` column owns a dedicated placeholder `property_definitions` row
(`database_id = this_db`). That placeholder **never stores
`entity_properties(DATABASE_ROW)` cells**; it serves solely as the column's
unique cell key and is deleted when the column is deleted.

The projection binding lives in `database_columns.config` (`JSONB`, no SQL
migration required):

- `ColumnConfig::EntityProperty { source_column_id, target }`
  (`crates/databases/databases/core/src/models.rs`) — serialized as
  `{"kind": "entity_property", "source_column_id": "<uuid>", "target": {"kind": "property", "propertyId": "<uuid>"}}`
- `EntityPropertyTarget::Property { property_id }`
  (`crates/types/models/databases_types/src/ops.rs`, OpenAPI:
  `DatabaseEntityPropertyTarget`) — tagged enum so built-in metadata fields can
  be added later without migrating `config`
- `EntityPropertyTargetStatus` (`available | restricted | deleted`, OpenAPI:
  `DatabaseEntityPropertyTargetStatus`) and `EntityPropertySourceKind`
  (`Document | Task | Initiative | Company | Contact`) in
  `crates/databases/databases/core/src/models.rs`
- Write ops (`POST /api/databases/:id/ops`):
  - `NewColumn::EntityProperty { name, source_column, target }` (`source: "entity_property"`)
  - `ColumnChange::SetEntityProperty { source_column, target }` (`kind: "set_entity_property"`)
  - `ColumnResult::EntityPropertySet` (`kind: "entity_property_set"`)
  - Journal `ColumnChangeKind::SetEntityProperty` (`"set_entity_property"`)

### Schema and column config layout

```text
database_columns (table_id = T)
  ├── col_spec_doc     property_definition_id = def_spec_doc   config = null
  │                    (stored Entity column: Document, single-valued)
  │
  ├── col_review_doc   property_definition_id = def_review_doc config = null
  │                    (stored Entity column: Document, single-valued)
  │
  ├── col_spec_role    property_definition_id = def_ph_1       <-- DB-owned placeholder
  │                    config = EntityProperty {                   (0 DATABASE_ROW cells)
  │                      source_column_id: col_spec_doc,
  │                      target: Property { property_id: def_role }
  │                    }
  │
  └── col_review_role  property_definition_id = def_ph_2       <-- distinct placeholder
                       config = EntityProperty {                   satisfies UNIQUE(table_id,
                         source_column_id: col_review_doc,         property_definition_id)
                         target: Property { property_id: def_role }
                       }

property_definitions
  └── def_role  (custom/system Document property: Select + live property_options)
```

### Live definition hydration

Because the target property (e.g., `Role`) can be edited outside the database—
options added, renamed, recolored, or removed, or the definition deleted—schema
reads (`ColumnDetail`, `ColumnEntry`, `engine_table` in
`crates/databases/databases/core/src/catalog.rs`) resolve `target.property_id`
live for each viewer via `hydrate_entity_property_definition`:

1. Load `target.property_id` with its current `property_options`.
2. Enforce `#13983` definition-level access for the viewer (`PropertyOwner::System`
   is visible to all; `PropertyOwner::User` only to its owner;
   `PropertyOwner::Team` via team definition visibility;
   `PropertyOwner::Database` is never allowed as a target).
3. **If visible:** keep the placeholder's `id` on `ColumnDetail.definition` (so
   each column's cell key remains unique), hydrate live `data_type`,
   `is_multi_select`, `specific_entity_type`, and `property_options` from
   `target.property_id`, and populate `ColumnDetail.entity_property_status = "available"`,
   `ColumnDetail.entity_property_target_name = Some(target.display_name)`,
   `writable = false`, and `shared_outside_database = false`.
4. **If deleted or restricted for the viewer:** do not fail the table read and
   do not leak the private definition's name, type, or options. Return
   `entity_property_status = "deleted"` or `"restricted"`, omit
   `entity_property_target_name`, degrade `definition` to neutral
   `DataType::String`, `is_multi_select: false`, `specific_entity_type: None`,
   `property_options: []`, `writable: false`, and `NULL`/empty cells on every read.

## Read paths

### Live read-through hydration

Row hydration runs through the domain ports `EntityPropertyRowHydrator` and
`EntityPropertyCellHydrator`
(`crates/databases/databases/core/src/entity_property_hydration.rs`),
implemented by `PgEntityPropertyHydrator`
(`crates/databases/databases/outbound/src/pg_entity_property_hydrator.rs`) and
wired at the composition root (`services/document_storage_service/src/server.rs`,
`src/api/graphql_soup.rs`, and `databases_outbound::wiring::build_service`) into:

- `PropertiesEntityPropertyReader::with_database_row_hydrator`
  (`crates/graphql/graphql_properties/src/loaders.rs`) for
  `GraphqlSoupDatabaseRow` pages (`databaseViewRows`).
- `DatabasesServiceImpl::with_entity_property_hydrator`
  (`crates/databases/databases/core/src/service/storage.rs`) for
  `DatabaseStorageService` consumers such as CRM pipelines (`storage_tables`,
  `storage_rows_projected`, `storage_tables_rows`, and `apply_storage_ops` /
  `apply_storage_ops_in`), enforcing the same viewer `#13983` definition
  visibility, applicability, and per-viewer entity access checks.
- `DatabasesSql::with_entity_property_hydrator`
  (`crates/databases/database_sql/database_sql_runner/core/src/service.rs`, wired
  in both `services/document_storage_service/src/server.rs` and
  `crates/ai/primitives/agent_tools/src/tool_context.rs`) for interactive SQL
  queries only—saved queries intentionally pass `None` to avoid cross-viewer
  leakage.

When hydrating a page of rows (≤500 rows) for a table with at least one
`EntityProperty` column, values are read live from `entity_properties` in 2–3
batched indexed queries per page—never copied into `DATABASE_ROW` cells:

```text
GraphqlSoupDatabaseRow / interactive DatabasesSql (≤500 rows, viewer V)
  │
  ├─ 1. Load stored DATABASE_ROW cells (includes source_column_id EntityReference cells)
  │
  ├─ 2. PgEntityPropertyHydrator::hydrate_rows (span: database.entity_property.hydrate)
  │       ├─ load EntityProperty column specs for page rows (database.entity_property.load_specs)
  │       └─ filter targets by #13983 visibility + applicability
  │            └─ restricted / deleted targets ──► emit no cells (blank)
  │
  ├─ 3. Collect unique (source_kind, entity_id) from single-entity source cells
  │
  ├─ 4. One batched viewer-access check per distinct EntityPropertySourceKind
  │       (viewer_access::load_viewer_source_ids: active channels + teams + user_id)
  │       ├─ Document / Task ──► "Document" (deletedAt IS NULL) LEFT JOIN document_sub_type
  │       │                      gated by entity_access(document) OR (TEAM linkShare
  │       │                        with linkShareAccessLevel IS NOT NULL
  │       │                        AND document_id_is_guessable IS NOT TRUE)
  │       │                        sub_type = 'task' ──► storage type TASK
  │       │                        other             ──► storage type DOCUMENT
  │       ├─ Initiative      ──► initiative gated by entity_access(initiative) OR (TEAM linkShare
  │       │                        with linkShareAccessLevel IS NOT NULL)
  │       └─ Company/Contact ──► crm_companies / crm_contacts JOIN team_user
  │                              (unconditional crm_access OR team_role <> 'member',
  │                               visibility / hidden, and contact parent company team parity)
  │       └─ denied / deleted entity_ids dropped!
  │
  ├─ 5. Single batched get_bulk_entity_properties_values_filtered call
  │       (span: database.entity_property.load_values)
  │       for allowed (storage_type, entity_id) x visible target_property_ids
  │
  └─ 6. Inject each resolved PropertyValue onto GraphqlSoupDatabaseRow.properties
        under the column's PLACEHOLDER property_definition_id with a deterministic
        synthetic UUIDv5 property.id = projected_property_id(row_id, placeholder_def_id)
```

In `database_sql_engine`, `catalog::ColumnSchema` carries an optional
`read_only` (`readOnly?: boolean` in WASM/TS), set to `true` for
`EntityProperty` columns. That flag blocks SQL `INSERT`/`UPDATE` writes,
formula references, board group-by, and Soup `DATABASE_ROW` filter/group/join
key-hint pushdown in `crates/databases/database_sql/database_sql_engine/src/split.rs`,
`split/pushdown.rs`, and `engine.rs` (`join_hint`) (since no stored `DATABASE_ROW`
cell exists for the placeholder key); instead, the SQL engine folds predicates
and joins in memory against the hydrated rows.

### Server-side filtering and sorting (`PgViewRows`)

Pagination happens in Postgres before row hydration, so `PgViewRows`
(`crates/databases/databases/outbound/src/pg_view_rows.rs` and
`pg_view_rows/query.rs`) resolves any `EntityProperty` column referenced in
`WHERE` or `ORDER BY` with identical per-viewer access enforcement. Without
this, a viewer could filter `Review Role = 'Confidential'` to infer values on a
secret document they cannot open.

`DatabaseViewRows` passes `ViewRowsContext` (`viewer_user_id` +
`ViewEntityProperty` entries, also included in the keyset cursor schema hash so
cursors invalidate if bindings or visibility change). `viewer_source_ids` are
loaded via `viewer_access::load_viewer_source_ids` only when the query actually
joins a `Document`, `Task`, or `Initiative` entity-property column; the
`database.view_rows.page` span records `database.entity_property_joins` and
`database.viewer_sources_count`.

```text
database_rows r
  │
  │  If target_property_id is None (restricted/deleted) or viewer_user_id is None:
  │    ──► emit typed NULL for v{i} and NULL::jsonb for raw{i} (zero joins!)
  │
  │  Otherwise, 2-hop access-gated LEFT JOIN (push_entity_property_joins):
  │
  ├─ Hop 1: source EntityReference cell on r (regex-guarded single UUID)
  │    LEFT JOIN entity_properties src{i}
  │      ON src{i}.entity_id = r.id::text
  │     AND src{i}.entity_type = 'DATABASE_ROW'
  │     AND src{i}.property_definition_id = $source_definition_id
  │     AND src{i}.values->>'type' = 'EntityReference'
  │     AND jsonb_array_length(src{i}.values->'value') = 1
  │     AND src{i}.values->'value'->0->>'entity_type' = '<EXPECTED_TYPE>'
  │     AND src{i}.values->'value'->0->>'entity_id' ~ '<UUID_REGEX>'
  │
  ├─ Access + subtype gate (example: Document source column)
  │    LEFT JOIN "Document" doc{i}
  │      ON doc{i}.id = src{i}.values->'value'->0->>'entity_id'
  │     AND doc{i}."deletedAt" IS NULL
  │     AND (entity_access(document, $viewer_source_ids)
  │          OR (TEAM linkShare on owner_team(doc{i}.owner)
  │              AND document_id_is_guessable(doc{i}.id, doc{i}.owner) IS NOT TRUE))
  │    LEFT JOIN document_sub_type dst{i}
  │      ON dst{i}.document_id = doc{i}.id
  │
  └─ Hop 2: target entity's live property value
       LEFT JOIN entity_properties p{i}
         ON p{i}.entity_id = doc{i}.id
        AND p{i}.entity_type = CASE
              WHEN dst{i}.sub_type = 'task' THEN 'TASK'::property_entity_type
              ELSE 'DOCUMENT'::property_entity_type
            END
        AND p{i}.property_definition_id = $target_property_id
```

Because `p{i}.values` uses the same `entity_properties.values` JSONB schema as
stored `DATABASE_ROW` cells, existing `cell()`, `sort_value()`, `predicate()`,
and `seek()` generation handles every property type unchanged. The
`DATABASE_ROW`-only partial GIN optimization (`membership_index`) is skipped
for `EntityProperty` columns so the planner does not rely on an inapplicable
index.

## Realtime sync

A projected cell can change for two reasons while a database view is open:

```text
Path A: Source column edited on the table (e.g. Spec Doc: Doc A -> Doc B)
  apply_ops ──► bumps database_tables.version ──► table change subscription
                                                        │
                                                        ▼
                                            refetch page ──► live hydration reads Doc B

Path B: Referenced entity edited outside the database (or access revoked)
  PropertiesService::set_entity_property (or access change)
      │
      ├─ Remote / another tab:
      │    Kafka macro.properties ──► soup_realtime ──► GraphQL soupUpdates push
      │      (SoupUpdated / GraphqlCacheDeletion)
      │      ──► graphql-soup-websocket.ts ──► notifyEntityPropertySoupUpdates()
      │
      └─ Same tab:
           lib/queries/properties/entity.ts ──► notifyEntityPropertyEntityChanged()
                                                        │
                                                        ▼
                entity-property-revalidation.ts (registerEntityPropertySoupReader)
                  normalized keys: GraphqlSoupDocument / GraphqlSoupInitiative /
                                   GraphqlSoupCrmCompany / GraphqlSoupCrmContact
                                                        │
                                                        ▼
                DatabaseGrid -> useEntityPropertySync() checks
                  visibleReferencedEntityKeys(columns, rows)
                                                        │
                                                        ▼  debounced (300 ms)
                                             refreshInBackground on active view
```

## Security and invariants

- **Never copy entity property values into `DATABASE_ROW` cells.** `DATABASE_ROW`
  cells are shared across every viewer of the database. Copying a document's
  property onto a row would leak both restricted-entity values and private/team
  property definitions (`#13983`) to viewers who lack access, and would drift
  whenever entity properties or folder/team grants change.
- **Deterministic synthetic `GraphqlProperty.id` (`projected_property_id`).**
  `PgEntityPropertyHydrator` derives a deterministic UUIDv5 per
  `(row_id, placeholder_definition_id)` for each projected cell instead of
  reusing the underlying entity's `entity_properties.id`. Because the web
  normalized GraphQL cache keys records by `GraphqlProperty:<id>`, reusing the
  source property's ID would collide across two columns projecting the same
  entity, across rows referencing the same entity, and with the entity's own
  cached property record.
- **Formula materialization leak guard (`derivation.rs` & `check_formula`).**
  Formula columns materialize their outputs into shared `DATABASE_ROW` cells in
  `crates/databases/databases/core/src/derivation.rs`. Allowing a `Formula` to
  reference an `EntityProperty` column would copy viewer-specific entity data
  into shared storage. Both `databases_core` (`check_formula`) and
  `database_sql_engine` (`formula.rs`, via `read_only`)—and the web formula
  catalog (`apps/web/src/features/database/core/formula.ts`)—reject any formula
  referencing an `EntityProperty` column.
- **Saved SQL queries do not hydrate entity properties.** `DatabasesSql` enables
  `EntityPropertyRowHydrator` only on interactive viewer-scoped queries; saved
  queries (`service/saved_query.rs`) keep `None` so shared query definitions
  cannot leak viewer-specific entity properties across viewers.
- **Source column validation and protection.**
  - `source_column_id` must be a single-valued (`!is_multi_select`) stored
    `Entity` column on the same table, targeting a supported
    `EntityPropertySourceKind` (no `Link` columns, no chaining off another
    `EntityProperty` column).
  - `target.property_id` must exist, pass viewer definition access (`#13983`),
    not be database-owned (`PropertyOwner::Database`), and be applicable to the
    source column's entity kind (`is_property_applicable_to` and
    `!is_company_deal_property` for `Company`). Duplicate `(source_column, target)`
    projections on the same table are rejected.
  - `delete_column` and `change_type` refuse removing or retyping a source
    column while any `EntityProperty` column references it.
- **Read-only column guards.** `change_type`, `add_options`, `update_option`,
  `delete_option`, and `RowsChange` cell writes targeting an `EntityProperty`
  column are refused. Board layout grouping (`ViewLayout::Board`) refuses
  grouping by an `EntityProperty` column, and forms (`forms_core`) exclude them.
- **Duplication and undo.** Duplicating a table or database (`duplicate.rs`)
  remaps `source_column_id` to the duplicated table's new `ColumnId` while
  keeping `target` unchanged. Creating, renaming, retargeting
  (`SetEntityProperty`), and deleting the column are normal journaled schema
  operations.
- **Graceful degradation.** If the target property definition is deleted or the
  viewer lacks access to it, table reads still succeed: `ColumnDetail` reports
  `entity_property_status: "deleted" | "restricted"`, neutral `String`
  definition with empty options, and blank (`NULL`) cells without leaking
  private definition metadata. If a row's referenced entity is inaccessible or
  deleted, its cell renders blank and filters/sorts as `NULL`.

## Supported entity types

| `EntityPropertySourceKind` | UI column | `entity_properties.entity_type` | Viewer access gate | Notes |
| --- | --- | --- | --- | --- |
| `Document` | Documents | `TASK` if `document_sub_type.sub_type = 'task'`, else `DOCUMENT` | `entity_access(document)` or `TEAM` link share + `"Document"."deletedAt" IS NULL` | Resolves `DOCUMENT`→`TASK` storage split on both hydration and `PgViewRows`. |
| `Task` | Tasks | `TASK` | Same `"Document"` + `entity_access`/`TEAM` gate, requiring `sub_type = 'task'` | Task-specific system properties apply. |
| `Initiative` | Projects | `INITIATIVE` | `entity_access(initiative)` or `TEAM` link share | Matches Projects column in database UI. |
| `Company` | CRM pipelines | `COMPANY` | `team_user` (`crm_access` / `team_role` / `visibility` / `hidden`) | Excludes legacy company deal fields (`is_company_deal_property`). |
| `Contact` | CRM pipelines | `CONTACT` | `team_user` + optional parent `crm_companies` visibility/hidden gate | Mirrors CRM contact visibility rules. |

## Feature flag and web entry points

- **Feature flag:** `enableEntityPropertyColumns` (`env: 'ENABLE_ENTITY_PROPERTY_COLUMNS'`,
  default `DEV_MODE_ENV || LOCAL_ONLY`)
  in `apps/web/src/lib/core/constant/featureFlags.ts`.
- **Schema & view mapping:** `DatabaseEntityPropertyColumn` /
  `EntityPropertyTargetStatus` (`apps/web/src/features/database/core/database-view.ts`),
  `entityPropertySourceColumns` / `defaultEntityPropertyColumnName` /
  `groupEntityPropertyDefinitions` / `entityPropertyLinkLabel` /
  `entityPropertyStatusMessage` (`apps/web/src/features/database/core/entity-property.ts`),
  `toViewColumn` (`apps/web/src/features/database/queries/column-detail.ts`),
  `databaseSqlSchema` (`apps/web/src/lib/core/database-sql/catalog.ts`).
- **UI (desktop & mobile):** `ColumnTypeMenu` (`apps/web/src/features/database/components/column-type-menu.tsx`),
  `DatabaseColumnHeader` (`apps/web/src/features/database/components/database-column-header.tsx`),
  `EntityPropertyEditor` / `EntityPropertyColumnEditor` / `EntityPropertyColumnPopover`
  (`apps/web/src/features/database/components/entity-property-editor.tsx`),
  `EntityPropertyEditingContext` (`apps/web/src/features/database/context/entity-property-editing.ts`),
  `useEntityPropertyDefinitions` / `APP_ENTITY_PROPERTY_HOST` (`apps/web/src/features/block-database/queries/entity-property-definitions.ts`),
  `ColumnMenuDrawer` (`apps/web/src/features/database/views/mobile/column-menu-drawer.tsx`),
  `DatabaseRecords` (`apps/web/src/features/database/views/database-records.tsx`),
  `createDatabaseController` (`apps/web/src/features/database/primitives/database-controller.ts`).
- **Realtime sync:** `entity-property-revalidation.ts`
  (`apps/web/src/lib/queries/soup/graphql/entity-property-revalidation.ts`) and
  `useEntityPropertySync` / `visibleReferencedEntityKeys`
  (`apps/web/src/features/block-database/queries/entity-property-sync.ts`,
  wired in `apps/web/src/features/block-database/component/DatabaseGrid.tsx`
  and `apps/web/src/features/crm/pipeline-adapter.tsx`).

## Follow-ups

- **Two-way inline write-through:** Hydrate per-row entity `Edit` access and
  route inline cell edits through `PropertiesService::set_entity_property`
  (outside the database table journal), with non-journal undo and per-row
  read-only fallback.
- **Built-in entity metadata:** Extend `EntityPropertyTarget` with a `Builtin`
  variant (Owner, Folder, Created, Updated) without changing
  `database_columns.config` storage.
- **Multi-entity source columns and rollups:** Support `is_multi_select` entity
  columns once list-of-scalars / rollup aggregation semantics exist.
- **`"All"` virtual tables:** Reuse the same read-through hydration, access
  gating, and `PgViewRows` join machinery for virtual entity tables.
