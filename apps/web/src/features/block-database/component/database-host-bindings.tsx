import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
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
import { useQueryClient } from '@tanstack/solid-query';
import { createMemo, createSignal, mapArray, onCleanup } from 'solid-js';
import { DatabaseRelationCell } from '../../database/components/database-relation-cell';
import type { ColumnUsage } from '../../database/context/column-usage';
import type { OptionEditing } from '../../database/context/option-editing';
import type { DatabaseRecordsBindings } from '../../database/context/records-bindings';
import type { DatabaseRelationSource } from '../../database/context/relation-source';
import type { DatabaseRowsSource } from '../../database/context/table-source';
import type { DatabaseApi } from '../../database/core/api';
import type { DatabaseCellFocus } from '../../database/core/cell-presence';
import type { DatabaseEntityType } from '../../database/core/column-inference';
import { convertedColumnName } from '../../database/core/column-schema';
import type { DatabaseDataSource } from '../../database/queries/api-source';
import type {
  DatabaseMentionPickerProps,
  DatabaseTextEditorProps,
} from '../../database-shared/cell-editors';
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
import { trackQueryRuns } from '../primitives/track-query-runs';
import { useDatabaseBoardPositions } from '../queries/board-positions';
import { createColumnCasts } from '../queries/column-casts';
import {
  addDatabaseColumnOptions,
  convertDatabaseColumn,
} from '../queries/columns';
import { createDatabaseRelations } from '../queries/database-relations';
import { useRelatedDatabaseSync } from '../queries/database-relations-sync';
import { useDatabaseSubscription } from '../queries/database-subscription';
import { createMacroDatabaseApi, editorTable } from '../queries/editor-api';
import { useEntityPropertySync } from '../queries/entity-property-sync';
import { useFormsAskingColumns } from '../queries/forms-usage';
import { deleteDatabaseOption, updateDatabaseOption } from '../queries/options';
import { relationTargets } from '../queries/relation-targets';
import { tableChangesOf } from '../queries/table-changes';
import { createDatabaseRowsSource, toViewColumn } from '../queries/table-rows';
import { refreshCardPositions } from '../queries/views';
import type { DatabaseGridProps } from './DatabaseGrid';

/** What a database host gives either records editor for one open table. */
export type DatabaseHostBindings = {
  api: DatabaseApi;
  data: DatabaseDataSource;
  /** Option edits, for a viewer who may edit the table. */
  optionEditing: OptionEditing;
  /** Columns the database's forms ask for. */
  columnUsage: ColumnUsage;
  records: DatabaseRecordsBindings;
};

type DatabaseHostBindingsProps = Pick<
  DatabaseGridProps,
  | 'databaseId'
  | 'schema'
  | 'host'
  | 'table'
  | 'view'
  | 'stored'
  | 'onOpenRelated'
  | 'onShareDatabase'
> & { tableId: string };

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

/**
 * Reads one table of a Macro database for a records editor: its rows and
 * their realtime updates, relations, mentions, column casts, board
 * positions and the other viewers' cells. Call it once per table.
 */
export function useDatabaseHostBindings(
  props: DatabaseHostBindingsProps
): DatabaseHostBindings {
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
  // Refreshes the related tables of each other database when it changes.
  createMemo(
    mapArray(relatedDatabases, (relatedId) =>
      useRelatedDatabaseSync(relatedId, () => {
        for (const target of linkTargets())
          if (target.databaseId === relatedId)
            refreshInBackground(relations(target.tableId));
      })
    )
  );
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
  const columnCasts = createColumnCasts({
    databaseId,
    tableId: props.tableId,
    version: () => table().table.version,
  });
  return {
    api: createMacroDatabaseApi(databaseId, queryClient),
    data: { table: () => editorTable(table()), rows: source },
    optionEditing,
    columnUsage: useFormsAskingColumns(() => databaseId),
    records: {
      boardPositions,
      onCellFocus: setFocusedCell,
      get remoteUsers() {
        return remoteUsers();
      },
      renderTextEditor,
      renderTextValue,
      renderLinkValue,
      renderMentionPicker,
      renderMentionValue,
      onOpenDocumentMention: openDocumentMention,
      onOpenProjectMention: openProjectMention,
      onOpenDatabaseRowMention: openDatabaseRowMention,
      onCopyRecordLink: copyRecordLink,
      get onShareRecord() {
        return props.onShareDatabase;
      },
      onProjectReferencesChanged: refreshReferencedProjects,
      renderRelationCell: (cell) => (
        <DatabaseRelationCell
          {...cell}
          source={relations(cell.column.relation.tableId)}
          onOpen={(rowId) =>
            props.onOpenRelated?.({ ...cell.column.relation, rowId })
          }
        />
      ),
      get relationTables() {
        return relationTables();
      },
      columnCasts,
      onConvertColumn: (columnId, conversion) =>
        convertDatabaseColumn({
          databaseId,
          tableId: props.tableId,
          columnId,
          to: conversion.to,
          name: convertedColumnName(
            conversion.columnName,
            conversion.label,
            table().columns.map((column) => toViewColumn(column).name)
          ),
        }),
    },
  };
}
