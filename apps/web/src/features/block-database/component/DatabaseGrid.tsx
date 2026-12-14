import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { toast } from '@core/component/Toast/Toast';
import { writeClipboardData } from '@core/util/dataTransfer';
import { fireAndForget } from '@core/util/fireAndForget';
import { buildSimpleEntityUrl } from '@core/util/url';
import { refreshInBackground } from '@queries/database-sql/create-database-sql-query';
import {
  applyDatabaseOps,
  applyDatabaseTableVersions,
  onDatabaseBatchCommitted,
  onDatabaseTableAdvanced,
  useDatabaseDetailQuery,
  useDatabasesQuery,
} from '@queries/storage/databases';
import {
  useDatabaseAwareness,
  useDatabaseTableChanges,
} from '@queries/storage/databases-sync';
import type { DatabaseView } from '@service-storage/generated/schemas/databaseView';
import type { TableDetail } from '@service-storage/generated/schemas/tableDetail';
import { useQueryClient } from '@tanstack/solid-query';
import {
  createMemo,
  createSignal,
  For,
  type JSX,
  onCleanup,
  Show,
  Suspense,
} from 'solid-js';
import { RecordsSkeleton } from '../../database/components/database-load-state';
import { DatabaseRelationCell } from '../../database/components/database-relation-cell';
import type { DatabaseCellFocus } from '../../database/components/database-table';
import type {
  DatabaseMentionPickerProps,
  DatabaseTextEditorProps,
} from '../../database/components/grid-cell';
import { ColumnUsageContext } from '../../database/context/column-usage';
import { DatabaseProvider } from '../../database/context/database';
import {
  type OptionEditing,
  OptionEditingContext,
} from '../../database/context/option-editing';
import type { DatabaseRelationSource } from '../../database/context/relation-source';
import type { DatabaseRowsSource } from '../../database/context/table-source';
import type { DatabaseEntityType } from '../../database/core/column-inference';
import { convertedColumnName } from '../../database/core/column-schema';
import type { DatabaseRelatedDestination } from '../../database/core/database-relations';
import type { ViewChange } from '../../database/core/view-state';
import { DatabaseRecords } from '../../database/views/database-records';
import type {
  DatabaseRecordsActions,
  DatabaseRecordsViewProps,
} from '../../database/views/database-records-view';
import { useDatabaseEditor } from '../../database-v2/primitives/database-editor';
import { DatabaseRecordsV2 } from '../../database-v2/views/database-records-v2';
import {
  DatabaseLinkValue,
  DatabaseMentionPicker,
  DatabaseMentionValue,
  DatabaseTextEditor,
  DatabaseTextValue,
} from '../database-mentions';
import {
  createDatabaseDocumentNavigation,
  createDatabaseProjectNavigation,
  createDatabaseRowNavigation,
  refreshReferencedProjects,
} from '../navigation-adapter';
import {
  type DatabaseGridHost,
  trackQueryRuns,
} from '../primitives/track-query-runs';
import { useDatabaseBoardPositions } from '../queries/board-positions';
import { createColumnCasts } from '../queries/column-casts';
import {
  addDatabaseColumnOptions,
  convertDatabaseColumn,
} from '../queries/columns';
import { createDatabaseRelations } from '../queries/database-relations';
import { useRelatedDatabaseSync } from '../queries/database-relations-sync';
import {
  type DatabaseSchemaSource,
  useDatabaseSubscription,
} from '../queries/database-subscription';
import { createMacroDatabaseApi, editorTable } from '../queries/editor-api';
import { APP_ENTITY_PROPERTY_HOST } from '../queries/entity-property-definitions';
import { useEntityPropertySync } from '../queries/entity-property-sync';
import { useFormsAskingColumns } from '../queries/forms-usage';
import { deleteDatabaseOption, updateDatabaseOption } from '../queries/options';
import { relationTargets } from '../queries/relation-targets';
import { tableChangesOf } from '../queries/table-changes';
import { createDatabaseRowsSource, toViewColumn } from '../queries/table-rows';
import { refreshCardPositions } from '../queries/views';
import { DatabaseGridSkeleton } from './DatabaseCardSkeleton';

export type DatabaseGridProps = {
  /** Host framing for the records area, below the toolbar. */
  contentClass?: string;
  tablePreview?: DatabaseRecordsViewProps['tablePreview'];
  databaseId: string;
  /** Whether the host read this database's schema as it opened. */
  schema: DatabaseSchemaSource;
  /** Where the grid is shown, for analytics. */
  host: DatabaseGridHost;
  table: TableDetail;
  canEdit: boolean;
  /** The view on screen: a stored one, or the table's own All records. */
  view: DatabaseView;
  stored: boolean;
  preparingView?: boolean;
  onViewChange?: (change: ViewChange) => void;
  onClearConstraints?: () => void;
  actionsRef?: (actions: DatabaseRecordsActions) => void;
  renderToolbar?: (actions: DatabaseRecordsActions) => JSX.Element;
  onOpenRelated?: (destination: DatabaseRelatedDestination) => void;
  /** Opens a clicked record somewhere else in place of the record panel; returns whether it did. */
  onOpenRecord?: (rowId: string) => boolean;
  /** Opens sharing for the parent database from the record panel, when permitted. */
  onShareDatabase?: () => void;
};

/** Production composition. A table switch owns a new query/controller lifetime. */
export function DatabaseGrid(props: DatabaseGridProps) {
  const editor = useDatabaseEditor();
  const skeleton = () =>
    props.tablePreview ? (
      <DatabaseGridSkeleton />
    ) : (
      <RecordsSkeleton
        layout={props.view.layout.kind}
        toolbar={!!props.renderToolbar}
        contentClass={props.contentClass}
      />
    );
  return (
    <Suspense fallback={skeleton()}>
      <Show when={editor() !== 'loading'} fallback={skeleton()}>
        <Show when={props.table.table.id} keyed>
          {(tableId) => (
            <TableAdapter {...props} tableId={tableId} v2={editor() === 'v2'} />
          )}
        </Show>
      </Show>
    </Suspense>
  );
}

const renderTextEditor = (editor: DatabaseTextEditorProps) => (
  <DatabaseTextEditor {...editor} />
);
const renderTextValue = (value: string) => <DatabaseTextValue value={value} />;
const renderLinkValue = (url: string) => <DatabaseLinkValue url={url} />;
const renderMentionPicker = (picker: DatabaseMentionPickerProps) => (
  <DatabaseMentionPicker {...picker} />
);
const renderMentionValue = (id: string, entityType: DatabaseEntityType) => (
  <DatabaseMentionValue id={id} entityType={entityType} />
);

/** A link column's target: the database and table its rows live in. */
type LinkTarget = { databaseId: string; tableId: string };

/** The source with each relation column carrying the related rows' names. */
function withRelationLabels(
  source: DatabaseRowsSource,
  relations: (tableId: string) => DatabaseRelationSource
): DatabaseRowsSource {
  const columns = createMemo(() =>
    source.columns().map((column) =>
      column.relation
        ? {
            ...column,
            relation: {
              ...column.relation,
              labels: Object.fromEntries(
                relations(column.relation.tableId)
                  .rows()
                  .map((row) => [row.id, row.name])
              ),
            },
          }
        : column
    )
  );
  return { ...source, columns };
}

/** Refreshes the related tables of one other database when it changes. */
function RelatedDatabaseSync(props: {
  databaseId: string;
  targets: LinkTarget[];
  relations: (tableId: string) => DatabaseRelationSource;
}) {
  useRelatedDatabaseSync(props.databaseId, () => {
    for (const target of props.targets)
      if (target.databaseId === props.databaseId)
        refreshInBackground(props.relations(target.tableId));
  });
  return null;
}

function TableAdapter(
  props: DatabaseGridProps & { tableId: string; v2: boolean }
) {
  const canEdit = createMemo(() => props.canEdit);

  const queryClient = useQueryClient();
  const openDocumentMention = createDatabaseDocumentNavigation();
  const openProjectMention = createDatabaseProjectNavigation();
  const openDatabaseRowMention = createDatabaseRowNavigation();
  const copyRecordLink = (rowId: string) => {
    const url = buildSimpleEntityUrl(
      { type: 'database', id: databaseId },
      { tableId: props.tableId, rowId }
    );
    fireAndForget(
      (async () => {
        const copied = await writeClipboardData({ 'text/plain': url });
        if (copied) toast.success('Link copied');
        else toast.failure(t('entityActions.toastCopyFailed', { count: 1 }));
      })(),
      'database-copy-row-link'
    );
  };
  // Keep the final schema for this table available to already-queued writes
  // after its tab is closed; a new selected table must never redirect them.
  let ownedTable = props.table;
  const table = () => {
    if (props.table.table.id === props.tableId) ownedTable = props.table;
    return ownedTable;
  };
  const databaseId = props.databaseId;
  const detail = useDatabaseDetailQuery(() => databaseId);
  const linkTargets = (): LinkTarget[] =>
    table().columns.flatMap((column) =>
      column.column.config?.kind === 'link'
        ? [
            {
              databaseId: column.column.config.database_id,
              tableId: column.column.config.table_id,
            },
          ]
        : []
    );
  const relatedDatabases = () => [
    ...new Set(
      linkTargets()
        .map((target) => target.databaseId)
        .filter((id) => id !== databaseId)
    ),
  ];
  const relations = createDatabaseRelations({
    targets: linkTargets,
    onTableChanged: (listener) =>
      useDatabaseTableChanges((change) => listener(change.tableId)),
  });
  trackQueryRuns({
    databaseId,
    tableId: props.tableId,
    host: props.host,
    view: () => props.view,
  });
  const source = withRelationLabels(
    createDatabaseRowsSource({
      databaseId,
      table,
      view: () => props.view,
      applyOps: (ops) => applyDatabaseOps(databaseId, ops),
      changes: (readRows) =>
        tableChangesOf({ databaseId, tableId: props.tableId, readRows }),
      onTableChanged: (listener) => {
        useDatabaseTableChanges((change) => {
          if (
            change.databaseId !== databaseId ||
            change.tableId !== props.tableId
          )
            return;
          listener(change.version);
          if (props.stored && props.view.layout.kind === 'board')
            fireAndForget(
              refreshCardPositions(databaseId, props.view.id),
              'database-cache'
            );
        });
        // An undo or redo is read back as soon as it answers, ahead of its ping.
        onCleanup(
          onDatabaseTableAdvanced((change) => {
            if (
              change.databaseId === databaseId &&
              change.tableId === props.tableId
            )
              listener(change.version);
          })
        );
      },
      onCommitted: (listener) => {
        onCleanup(
          onDatabaseBatchCommitted((batch) => {
            const version = batch.tableVersions[props.tableId];
            if (batch.databaseId === databaseId && version !== undefined)
              listener(version);
          })
        );
      },
      applyVersions: (versions) =>
        applyDatabaseTableVersions(databaseId, versions),
      addOption: (columnId, label) =>
        addDatabaseColumnOptions({
          databaseId,
          tableId: props.tableId,
          columnId,
          labels: [label],
        }),
    }),
    relations
  );
  usePending('database.rows', source.loading);
  // Embedded grids have no database BlockContainer to subscribe for them.
  // Tracking is reference-counted across grids and full database blocks.
  useDatabaseSubscription(
    databaseId,
    () => refreshInBackground(source),
    props.schema
  );
  useEntityPropertySync({
    columns: source.columns,
    rows: () => source.snapshot()?.rows ?? [],
    onRefresh: () => refreshInBackground(source),
  });
  const boardPositions = useDatabaseBoardPositions(
    databaseId,
    () => props.view,
    () => props.stored
  );
  const optionEditing: OptionEditing = {
    update: (columnId, optionId, change) =>
      updateDatabaseOption(
        { databaseId, tableId: props.tableId, columnId, optionId },
        change
      ),
    remove: (columnId, optionId) =>
      deleteDatabaseOption({
        databaseId,
        tableId: props.tableId,
        columnId,
        optionId,
      }),
  };
  const [focusedCell, setFocusedCell] = createSignal<DatabaseCellFocus>();
  const awareness = useDatabaseAwareness(
    () => databaseId,
    () => ({ tableId: props.tableId, ...focusedCell() })
  );
  const remoteUsers = () =>
    awareness.remote().filter((user) => user.tableId === props.tableId);
  const viewerDatabases = useDatabasesQuery();
  const relationTables = () =>
    relationTargets(
      detail.isSuccess ? detail.data : undefined,
      viewerDatabases.isSuccess ? viewerDatabases.data : []
    );
  const formsAsking = useFormsAskingColumns(() => databaseId);
  const columnCasts = createColumnCasts({
    databaseId,
    tableId: props.tableId,
    version: () => table().table.version,
  });
  return (
    <>
      <For each={relatedDatabases()}>
        {(id) => (
          <RelatedDatabaseSync
            databaseId={id}
            targets={linkTargets()}
            relations={relations}
          />
        )}
      </For>
      <StaticMarkdownContext>
        <ColumnUsageContext.Provider value={formsAsking}>
          <OptionEditingContext.Provider
            value={canEdit() ? optionEditing : undefined}
          >
            <DatabaseProvider
              api={createMacroDatabaseApi(databaseId, queryClient)}
              tableId={props.tableId}
              view={props.view}
              capabilities={{
                editRows: canEdit(),
                addRows: canEdit(),
                editColumns: canEdit(),
              }}
              data={{ table: () => editorTable(table()), rows: source }}
              inferNewColumns
            >
              <Show
                when={!props.v2}
                fallback={
                  <DatabaseRecordsV2 contentClass={props.contentClass} />
                }
              >
                <DatabaseRecords
                  tablePreview={props.tablePreview}
                  entityPropertyHost={APP_ENTITY_PROPERTY_HOST}
                  contentClass={
                    props.contentClass ??
                    'mx-4 mb-4 mt-1 rounded-xl border border-edge-muted'
                  }
                  view={props.view}
                  stored={props.stored}
                  preparingView={props.preparingView}
                  onViewChange={props.onViewChange}
                  onClearConstraints={props.onClearConstraints}
                  boardPositions={boardPositions}
                  onCellFocus={setFocusedCell}
                  remoteUsers={remoteUsers()}
                  renderTextEditor={renderTextEditor}
                  renderTextValue={renderTextValue}
                  renderLinkValue={renderLinkValue}
                  renderMentionPicker={renderMentionPicker}
                  renderMentionValue={renderMentionValue}
                  onOpenDocumentMention={openDocumentMention}
                  onOpenProjectMention={openProjectMention}
                  onOpenDatabaseRowMention={openDatabaseRowMention}
                  onCopyRecordLink={copyRecordLink}
                  onShareRecord={props.onShareDatabase}
                  onProjectReferencesChanged={refreshReferencedProjects}
                  onOpenRecord={props.onOpenRecord}
                  renderRelationCell={(cell) => (
                    <DatabaseRelationCell
                      {...cell}
                      source={relations(cell.column.relation.tableId)}
                      onOpen={(rowId) =>
                        props.onOpenRelated?.({
                          ...cell.column.relation,
                          rowId,
                        })
                      }
                    />
                  )}
                  relationTables={relationTables()}
                  columnCasts={columnCasts}
                  onConvertColumn={(columnId, conversion) =>
                    convertDatabaseColumn({
                      databaseId,
                      tableId: props.tableId,
                      columnId,
                      to: conversion.to,
                      name: convertedColumnName(
                        conversion.columnName,
                        conversion.label,
                        table().columns.map(
                          (column) => toViewColumn(column).name
                        )
                      ),
                    })
                  }
                  actionsRef={props.actionsRef}
                  renderToolbar={props.renderToolbar}
                />
              </Show>
            </DatabaseProvider>
          </OptionEditingContext.Provider>
        </ColumnUsageContext.Provider>
      </StaticMarkdownContext>
    </>
  );
}
