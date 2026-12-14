import { fireAndForget } from '@core/util/fireAndForget';
import { until } from '@solid-primitives/promise';
import { Button } from '@ui/components/Button';
import { DeleteDialog } from '@ui/components/DeleteDialog';
import { Skeleton } from '@ui/components/Skeleton';
import { cn } from '@ui/utils/classname';
import {
  type Accessor,
  createComputed,
  createMemo,
  type JSX,
  Match,
  on,
  onCleanup,
  Show,
  Switch,
  untrack,
} from 'solid-js';
import { match } from 'ts-pattern';
import type { BoardPositions } from '../../database-shared/board-positions';
import { filterConditionCount } from '../../database-shared/database-view-filters';
import { CompactTableMessage } from '../components/compact-table-message';
import type { DatabaseBoardControls } from '../components/database-board';
import {
  DatabaseLoadFailure,
  RecordsSkeleton,
} from '../components/database-load-state';
import type {
  DatabaseCellFocus,
  DatabaseCellPresence,
  DatabaseTableControls,
} from '../components/database-table';
import {
  DraftFailureNotice,
  HiddenRecordNotice,
  RefreshNotice,
  SaveFailureNotice,
  SchemaErrorNotice,
} from '../components/database-table-notices';
import {
  GridCell,
  GridCellPreview,
  type GridCellProps,
} from '../components/grid-cell';
import { RecordPanel } from '../components/record-panel';
import { RowName } from '../components/row-name';
import type { DatabaseRowsSource } from '../context/table-source';
import { toCellTimeRange } from '../core/cell-date-range';
import type {
  DatabaseColumnType,
  DatabaseEntityType,
} from '../core/column-inference';
import type {
  CreateDatabaseColumn,
  DatabaseColumnCastsSource,
  DatabaseColumnConversion,
  DatabaseColumnTypeChange,
  DatabaseRelationTargets,
  DatabaseSchemaChange,
} from '../core/column-schema';
import {
  type DatabaseCellValue,
  type DatabaseViewColumn,
  resolveCellMentionOpener,
} from '../core/database-view';
import type { GridCellEditorOptions } from '../core/grid-cell-editor';
import {
  canEditCell,
  type DatabaseRow,
  rowValue,
  tablePreviewRows,
  titleColumn,
} from '../core/table';
import type { DatabaseViewState, ViewChange } from '../core/view-state';
import {
  databaseReadMessage,
  databaseWriteMessage,
} from '../core/write-failure';
import { createColumnLayout } from '../primitives/column-layout';
import { createDraftRows } from '../primitives/draft-rows';
import { createHeldGridRows } from '../primitives/held-grid-rows';
import {
  createRecordActions,
  type RecordCreation,
} from '../primitives/record-actions';
import { createTableController } from '../primitives/table-controller';
import { DatabaseBoardView } from './database-board-view';
import { DatabaseTableView } from './database-table-view';
import { DatabaseTimelineView } from './database-timeline-view';

/** What the toolbar and the block can ask of the records on screen. */
export type DatabaseRecordsActions = {
  createRecord: () => Promise<boolean>;
  /** Saves a record with its values set; resolves whether it was saved. */
  createRow: (creation: RecordCreation) => Promise<boolean>;
  focusFirstCell: (canFocus?: () => boolean) => Promise<void>;
  focusColumn: (columnId: string) => boolean;
  openRecord: (rowId: string) => void;
  pending: Accessor<boolean>;
};

type RelationColumn = DatabaseViewColumn & {
  relation: NonNullable<DatabaseViewColumn['relation']>;
};

const isRelationColumn = (
  column: DatabaseViewColumn
): column is RelationColumn => column.relation !== undefined;

/** A relationship cell: the column always names the table its rows live in. */
export type RelationCellProps = GridCellEditorOptions & {
  column: RelationColumn;
  value: DatabaseCellValue;
  canEdit: boolean;
  onWrite: (value: DatabaseCellValue) => Promise<boolean>;
};

/** A table's records in the view's layout — a grid, a board or a timeline — with the record panel over them. */
export type DatabaseRecordsViewProps = {
  /** Host framing for the records area, below the toolbar. */
  contentClass?: string;
  tablePreview?: {
    maxRecords: number;
    renderFooter: (recordCount: number, hasMorePages: boolean) => JSX.Element;
  };
  name: string;
  source: DatabaseRowsSource;
  canEdit: boolean;
  /** Whether new records may be started here, when `canEdit`; they may unless false. */
  canAddRows?: boolean;
  /** The view on screen: a stored one, or the table's own All records. */
  view: DatabaseViewState;
  /** Whether the view is stored, so changing it changes it for everyone. */
  preparingView?: boolean;
  stored: boolean;
  onViewChange?: (change: ViewChange) => void;
  /** Clear the view's filter. */
  onClearConstraints?: () => void;
  /** A board's card places. */
  boardPositions?: BoardPositions;
  /** Starts a record in the host's own form in place of a board's inline card, with its lane's values. */
  onComposeRecord?: (values: Record<string, DatabaseCellValue>) => void;
  renderTextEditor?: GridCellProps['renderTextEditor'];
  renderTextValue?: GridCellProps['renderTextValue'];
  renderLinkValue?: GridCellProps['renderLinkValue'];
  renderMentionPicker?: GridCellProps['renderMentionPicker'];
  renderMentionValue?: GridCellProps['renderMentionValue'];
  /** Opens a record someone clicks somewhere else, in place of the record panel, as a view in a document opens its database; returns whether it did, else the panel opens. */
  onOpenRecord?: (rowId: string) => boolean;
  /** Opens document/file references in any column, including record panel fields. */
  onOpenDocumentMention?: (id: string) => void;
  /** Opens a Projects cell's project. */
  onOpenProjectMention?: (id: string) => void;
  /** Opens a database row cell's row directly in its database. */
  onOpenDatabaseRowMention?: (id: string) => void;
  /** Copies a direct link to a saved record; omitted on hosts without row URLs. */
  onCopyRecordLink?: (rowId: string) => void;
  /** Opens sharing for the parent database from the record panel, when permitted. */
  onShareRecord?: () => void;
  /** A Projects cell was written: projects open elsewhere read their rows again. */
  onProjectReferencesChanged?: () => void;
  /** Opens what a record's title mentions, such as a pipeline row's company, in place of editing it. */
  onOpenTitleMention?: (
    id: string,
    type: DatabaseEntityType,
    event?: MouseEvent | KeyboardEvent
  ) => void;
  renderRelationCell?: (props: RelationCellProps) => JSX.Element;
  relationTables?: DatabaseRelationTargets;
  columnCasts?: DatabaseColumnCastsSource;
  onCellFocus?: (cell: DatabaseCellFocus | undefined) => void;
  remoteUsers?: DatabaseCellPresence[];
  onChangeColumnType?: (
    columnId: string,
    change: DatabaseColumnTypeChange
  ) => DatabaseSchemaChange;
  onConvertColumn?: (
    columnId: string,
    conversion: DatabaseColumnConversion
  ) => DatabaseSchemaChange<string>;
  onDeleteColumn?: (columnId: string) => DatabaseSchemaChange;
  onReorderColumns?: (columnIds: string[]) => DatabaseSchemaChange;
  onRenameColumn?: (
    columnId: string,
    name: string,
    previousName: string
  ) => DatabaseSchemaChange;
  /** Hands the host the records' actions once they exist. */
  actionsRef?: (actions: DatabaseRecordsActions) => void;
  renderToolbar?: (actions: DatabaseRecordsActions) => JSX.Element;
  /** Create a new column at the end of the table and return its id. */
  createColumn?: CreateDatabaseColumn;
  addColumn?: (
    label?: string,
    onCreated?: (columnId: string) => boolean,
    /** A compact table with columns fits a plus, not a labelled button. */
    iconOnly?: boolean
  ) => JSX.Element;
};

export function DatabaseRecordsView(props: DatabaseRecordsViewProps) {
  const controller = createTableController(props.source, (mutation, result) =>
    records.recordSaved(mutation, result)
  );
  // Read once a value is typed, after the columns below are known.
  const draftRows = createDraftRows(controller, () => requiredColumns());
  const columns = () => props.source.columns();
  const rows = controller.rows;
  const layoutKind = () => props.view.layout.kind;

  // Requests made while the grid is not mounted wait for it.
  let table: DatabaseTableControls | undefined;
  const waitingForTable: ((controls: DatabaseTableControls) => void)[] = [];
  function withTable(request: (controls: DatabaseTableControls) => void) {
    if (table) request(table);
    else waitingForTable.push(request);
  }
  function tableReady(controls: DatabaseTableControls) {
    table = controls;
    for (const request of waitingForTable.splice(0)) request(controls);
    // Called while the grid sets up, so this runs when that grid goes.
    onCleanup(() => {
      if (table === controls) table = undefined;
    });
  }
  const editCell = (rowId: string, columnId: string) =>
    withTable((controls) => controls.editCell(rowId, columnId));
  /**
   * Leaves focus in a failed edit's cell as its notice closes, as an edit does.
   * `leaving` is a row about to go, a discarded draft or a deleted record.
   */
  function focusEditedCell(
    rowId?: string,
    columnId?: string,
    leaving?: string
  ) {
    if (layoutKind() !== 'table') return;
    table?.focusCell(
      rowId && columnId ? { rowId, columnId } : undefined,
      leaving
    );
  }
  const refreshNoticeShown = createMemo(
    () =>
      !!(
        controller.refreshWarning() ||
        (props.source.error() && controller.snapshot())
      )
  );
  let refreshNotice: HTMLDivElement | undefined;
  // Runs before the notice leaves the DOM, and never while the view is torn down.
  createComputed(
    on(
      refreshNoticeShown,
      (shown) => {
        if (!shown && refreshNotice?.contains(document.activeElement))
          focusEditedCell();
      },
      { defer: true }
    )
  );
  function focusFailedEdit(retrying: boolean) {
    const failure = controller.failure();
    if (!failure) return;
    match(failure.mutation)
      .with({ kind: 'cell' }, ({ rowId, columnId }) =>
        focusEditedCell(draftRows.gridRowId(rowId), columnId)
      )
      .with({ kind: 'clear' }, ({ rowIds, columnIds }) =>
        focusEditedCell(
          rowIds[0] && draftRows.gridRowId(rowIds[0]),
          columnIds[0]
        )
      )
      .with({ kind: 'create' }, ({ values }) =>
        focusEditedCell(draftRows.retryTarget(failure), Object.keys(values)[0])
      )
      .with({ kind: 'delete' }, ({ rowId }) =>
        focusEditedCell(
          undefined,
          undefined,
          retrying ? draftRows.gridRowId(rowId) : undefined
        )
      )
      .exhaustive();
  }
  /** Whether a grid row's cell has an edit queued or saving, a new record's first values included. */
  function cellPending(rowId: string, columnId: string) {
    if (draftRows.cellPending(rowId, columnId)) return true;
    const savedRowId = draftRows.savedRowId(rowId);
    return (
      savedRowId !== undefined && controller.cellPending(savedRowId, columnId)
    );
  }
  function focusColumn(columnId: string) {
    if (!props.canEdit || layoutKind() !== 'table') return false;
    withTable((controls) => controls.renameColumn(columnId));
    return true;
  }

  // The button is built again only when its label changes. Renaming a column
  // changes `columns()`, and a button rebuilt then, as the blur that saves the
  // name runs, takes the pointer press from under the user: no click follows.
  const addColumnLabel = createMemo(() =>
    columns().length ? undefined : 'Add first column'
  );
  const addColumn = createMemo(() =>
    props.addColumn?.(
      addColumnLabel(),
      focusColumn,
      !!props.tablePreview && !addColumnLabel()
    )
  );

  const columnLayout = createColumnLayout({
    view: () => props.view,
    columns,
    canEdit: () => props.canEdit,
    stored: () => props.stored,
    changeView: (change) => props.onViewChange?.(change),
    get saveColumnOrder() {
      return props.onReorderColumns;
    },
    get createColumn() {
      return props.createColumn;
    },
    renameColumn: (columnId) => {
      focusColumn(columnId);
    },
  });
  const visibleColumns = columnLayout.visibleColumns;
  // Columns a new record needs before it is created; the host fills the ones with a default.
  const requiredColumns = createMemo(() =>
    visibleColumns()
      .filter(
        (column) =>
          canEditCell(column) &&
          column.nullable === false &&
          column.defaultValue === undefined
      )
      .map((column) => column.id)
  );
  const canAddRows = () => props.canEdit && props.canAddRows !== false;
  const filtered = () => filterConditionCount(props.view.query.filter) > 0;
  const records = createRecordActions({
    controller,
    draftRows,
    source: props.source,
    columns,
    visibleColumns,
    layout: layoutKind,
    canEdit: () => props.canEdit,
    canAdd: canAddRows,
    constrained: filtered,
    editCell,
  });
  // Records the view itself opens, such as one just created, stay in its panel.
  function openRecord(rowId: string) {
    const savedId = draftRows.savedRowId(rowId);
    if (savedId && props.onOpenRecord?.(savedId)) return;
    records.open(rowId);
  }
  const gridRows = createHeldGridRows({
    rows: () =>
      canAddRows() && visibleColumns().some(canEditCell)
        ? draftRows.project(rows())
        : rows(),
    knownRows: controller.knownRows,
  });
  const visibleGridRows = createMemo(() => {
    if (!props.tablePreview) return gridRows.rows();
    const visible = tablePreviewRows(
      gridRows.rows(),
      props.tablePreview.maxRecords,
      draftRows.isUnsaved,
      gridRows.editingRowId()
    );
    // A compact table's filter that matches nothing says so, with Clear
    // filters, in place of an untouched blank row.
    const blank = draftRows.blankId();
    if (!filtered() || rows().length > 0 || gridRows.editingRowId() === blank)
      return visible;
    return visible.filter((row) => row.rowId !== blank);
  });
  // Records being looked at or typed into stay readable when they leave the view.
  // Only saved rows: a draft's own id means nothing to the engine.
  props.source.retain(() =>
    [...records.heldRowIds(), gridRows.editingRowId(), ...draftRows.serverIds()]
      .map((rowId) =>
        rowId === undefined ? undefined : draftRows.savedRowId(rowId)
      )
      .filter((rowId): rowId is string => rowId !== undefined)
  );
  let boardControls: DatabaseBoardControls | undefined;
  /** A timeline's new record starts today, so its bar shows where it can be dragged. */
  const timelineStart = (): Record<string, DatabaseCellValue> => {
    const layout = props.view.layout;
    if (layout.kind !== 'timeline') return {};
    const range = columns().find((column) => column.id === layout.range);
    if (!range?.writable) return {};
    const today = new Date();
    return {
      [range.id]: toCellTimeRange({ allDay: true, start: today, end: today }),
    };
  };
  const actions: DatabaseRecordsActions = {
    createRecord: async () =>
      match(layoutKind())
        .with('table', () => records.focusBlankRow())
        .with(
          'board',
          async () =>
            boardControls?.addCard() || records.createRow({ open: true })
        )
        .with('timeline', () =>
          records.createRow({ values: timelineStart(), open: true })
        )
        .exhaustive(),
    createRow: records.createRow,
    focusFirstCell: records.focusFirstCell,
    focusColumn,
    // A grid just mounted for a record from elsewhere has no rows to find it in yet.
    openRecord: (rowId) =>
      fireAndForget(
        until(() => props.source.snapshot()).then(() => records.reveal(rowId)),
        'database'
      ),
    pending: controller.pending,
  };
  props.actionsRef?.(actions);

  async function writeCell(
    row: DatabaseRow,
    column: DatabaseViewColumn,
    value: DatabaseCellValue,
    option?: string,
    columnType?: DatabaseColumnType
  ) {
    if (!props.canEdit || !column.writable) return false;
    if (option === undefined && rowValue(row, column.id) === value) return true;
    const saved = await controller.save(
      {
        kind: 'cell',
        rowId: row.rowId,
        columnId: column.id,
        value,
        ...(columnType ? { columnTypes: { [column.id]: columnType } } : {}),
      },
      { label: column.name, option }
    );
    // A project lists the rows that name it, so an open one reads them again.
    if (saved.isOk() && column.specificEntityType === 'INITIATIVE')
      props.onProjectReferencesChanged?.();
    return saved.isOk();
  }
  /** One cell of a saved record, by ids, as a timeline moves or regroups it. */
  function writeRowCell(
    rowId: string,
    columnId: string,
    value: DatabaseCellValue
  ) {
    const row = controller.knownRows().find((row) => row.rowId === rowId);
    const column = columns().find((column) => column.id === columnId);
    return row && column
      ? writeValue(row, column, value)
      : Promise.resolve(false);
  }
  /** A draft row's cells go to its draft; a saved row's to the table. */
  function writeValue(
    row: DatabaseRow,
    column: DatabaseViewColumn,
    value: DatabaseCellValue,
    option?: string,
    columnType?: DatabaseColumnType
  ) {
    return draftRows.has(row.rowId)
      ? draftRows.write(row.rowId, column.id, value, option, columnType)
      : writeCell(row, column, value, option, columnType);
  }
  function renderCell(
    row: Accessor<DatabaseRow>,
    column: Accessor<DatabaseViewColumn>,
    options?: GridCellEditorOptions
  ) {
    const write = (value: DatabaseCellValue) =>
      writeValue(row(), column(), value);
    const isTitle = () => column().id === titleColumn(columns())?.id;
    const mention = () =>
      resolveCellMentionOpener(column(), isTitle(), {
        document: props.onOpenDocumentMention,
        project: props.onOpenProjectMention,
        databaseRow: props.onOpenDatabaseRowMention,
        title: props.onOpenTitleMention,
      });
    const relationCell = () => {
      const render = props.renderRelationCell;
      const current = column();
      return render && isRelationColumn(current)
        ? { render, column: current }
        : undefined;
    };
    return (
      <Show
        when={relationCell()}
        fallback={
          <GridCell
            {...options}
            column={column()}
            rowCells={row().cells}
            emptyLabel={
              draftRows.needs(row().rowId, column().id)
                ? 'Required'
                : (options?.emptyLabel ?? '')
            }
            value={rowValue(row(), column().id)}
            canEdit={props.canEdit}
            renderTextEditor={props.renderTextEditor}
            renderTextValue={props.renderTextValue}
            renderLinkValue={props.renderLinkValue}
            renderMentionPicker={props.renderMentionPicker}
            renderMentionValue={props.renderMentionValue}
            onOpenMention={mention().open}
            shiftOpensMention={mention().shiftOpens}
            onMention={(mention) =>
              writeValue(row(), column(), mention.id, undefined, {
                dataType: 'ENTITY',
                entityType: mention.entityType,
              })
            }
            onWrite={write}
            onAddOption={(label, value) =>
              writeValue(row(), column(), value ?? label, label)
            }
          />
        }
      >
        {(cell) =>
          cell().render({
            ...options,
            get column() {
              return cell().column;
            },
            get value() {
              return rowValue(row(), column().id);
            },
            get canEdit() {
              return props.canEdit;
            },
            onWrite: write,
          })
        }
      </Show>
    );
  }
  const outcomeUnknown = () =>
    controller.failure()?.failure.kind === 'outcome-unknown';
  /** A failed change to this record, not to another row the panel does not show. */
  const recordSaveError = (rowId: string) => {
    const failed = controller.failure();
    return failed?.mutation.kind === 'cell' && failed.mutation.rowId === rowId
      ? `Your change to ${failed.label} was not saved.`
      : undefined;
  };
  const uncertainDraft = () => {
    const intent = controller.failure()?.createIntentId;
    return outcomeUnknown() && intent && draftRows.has(intent)
      ? intent
      : undefined;
  };
  const deleteColumn = () => {
    const remove = props.onDeleteColumn;
    return remove
      ? (columnId: string) =>
          remove(columnId).map(() => columnLayout.forgetColumn(columnId))
      : undefined;
  };
  const loadFailureMessage = () => {
    const failure = props.source.error();
    return failure ? databaseReadMessage(failure) : 'Try refreshing the table.';
  };

  return (
    <>
      {/* Rendered once: the toolbar's own props keep it current, and a rerun would close its open popovers. */}
      {untrack(() => props.renderToolbar?.(actions))}
      <div
        class={cn(
          'relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden',
          props.contentClass
        )}
      >
        <Show when={columnLayout.schemaError()}>
          {(message) => <SchemaErrorNotice message={message()} />}
        </Show>
        <Show when={controller.failure()}>
          {(failure) => (
            <SaveFailureNotice
              title={
                outcomeUnknown()
                  ? 'This row may already be saved.'
                  : `Could not save ${failure().label}.`
              }
              message={
                outcomeUnknown()
                  ? 'Check the latest rows against your draft, then discard the draft. Refreshing will not submit it again.'
                  : databaseWriteMessage(failure().failure)
              }
              actionLabel={outcomeUnknown() ? 'Refresh' : 'Retry'}
              pending={controller.pending()}
              onAction={() => {
                if (!outcomeUnknown()) focusFailedEdit(true);
                fireAndForget(records.retry(), 'database');
              }}
              onDiscard={
                uncertainDraft()
                  ? () => {
                      focusEditedCell(undefined, undefined, uncertainDraft());
                      records.dismissSaveFailure();
                    }
                  : undefined
              }
              onDismiss={() => {
                focusFailedEdit(false);
                controller.dismissFailure();
              }}
            />
          )}
        </Show>
        <Show when={refreshNoticeShown()}>
          <RefreshNotice
            ref={(element) => (refreshNotice = element)}
            onRefresh={() => fireAndForget(controller.refresh(), 'database')}
          />
        </Show>
        <Show when={records.hiddenRecord()}>
          {(row) => (
            <HiddenRecordNotice
              title={
                records.hiddenSavedRecord()?.created
                  ? records.hiddenSavedRecord()?.noEditableColumns ||
                    records.hiddenSavedRecord()?.unloaded
                    ? 'Record created'
                    : 'Record created outside this view'
                  : records.hiddenSavedRecord()?.unloaded
                    ? 'Record saved'
                    : 'Record saved outside this view'
              }
              message={
                records.hiddenSavedRecord()?.noEditableColumns ? (
                  'This view has no editable columns. Open the record to see its details.'
                ) : records.hiddenSavedRecord()?.unloaded ? (
                  'Open the record to view or edit it.'
                ) : (
                  <>
                    “
                    <RowName
                      row={row()}
                      column={titleColumn(columns())}
                      renderMentionValue={props.renderMentionValue}
                    />
                    ” doesn’t match your filters.
                  </>
                )
              }
              onOpen={() => openRecord(row().rowId)}
              onDismiss={records.dismissHiddenRecord}
            />
          )}
        </Show>
        <Show when={!controller.failure() ? draftRows.error() : undefined}>
          {(failure) => (
            <DraftFailureNotice
              message={
                draftRows.isUncertain(failure().id)
                  ? 'This row may already be saved. Check the latest rows, then discard this draft.'
                  : (failure().error ?? '')
              }
              actionLabel={
                draftRows.isUncertain(failure().id) ? 'Refresh' : 'Retry'
              }
              pending={controller.pending()}
              onAction={() => {
                if (draftRows.isUncertain(failure().id)) {
                  fireAndForget(controller.refresh(), 'database');
                  return;
                }
                focusEditedCell(failure().id, Object.keys(failure().cells)[0]);
                fireAndForget(records.retry(), 'database');
              }}
              onDiscard={
                draftRows.isUncertain(failure().id)
                  ? () => {
                      focusEditedCell(undefined, undefined, failure().id);
                      draftRows.discardUncertain(failure().id);
                    }
                  : undefined
              }
            />
          )}
        </Show>
        <Switch>
          <Match when={props.source.loading() || props.preparingView}>
            <Show
              when={props.tablePreview && layoutKind() === 'table'}
              fallback={<RecordsSkeleton layout={layoutKind()} />}
            >
              <Skeleton.Table
                label="Loading records"
                class="rounded-lg border border-ink/12"
                rows={3}
                columns={2}
                toolbar={false}
              />
            </Show>
          </Match>
          <Match when={!controller.snapshot()}>
            <Show
              when={props.tablePreview}
              fallback={
                <DatabaseLoadFailure
                  title="This table could not be loaded"
                  message={loadFailureMessage()}
                  onRetry={() =>
                    fireAndForget(controller.refresh(), 'database')
                  }
                />
              }
            >
              {/* A compact table fails in one framed row, not a page-sized
                  notice inside the document. */}
              <div
                role="alert"
                class="flex min-h-9 flex-wrap items-center gap-x-2 rounded-lg border border-ink/12 px-3 py-1 text-xs text-ink-muted"
              >
                {loadFailureMessage()}
                <Button
                  variant="ghost"
                  size="xs"
                  onClick={() =>
                    fireAndForget(controller.refresh(), 'database')
                  }
                >
                  Try again
                </Button>
              </div>
            </Show>
          </Match>
          <Match when={layoutKind() === 'board'}>
            <DatabaseBoardView
              view={props.view}
              source={props.source}
              rows={rows()}
              columns={columns()}
              positions={
                props.boardPositions ?? {
                  state: () => ({ kind: 'ready', positions: [] }),
                }
              }
              canEdit={props.canEdit}
              onViewChange={
                !props.stored || props.canEdit ? props.onViewChange : undefined
              }
              renderCell={renderCell}
              renderTextValue={props.renderTextValue}
              renderLinkValue={props.renderLinkValue}
              renderMentionValue={props.renderMentionValue}
              rowPending={controller.rowPending}
              createPending={controller.createPending}
              createComplete={controller.createComplete}
              onOpen={openRecord}
              onCreate={canAddRows() ? records.createRow : undefined}
              onCompose={canAddRows() ? props.onComposeRecord : undefined}
              controlsRef={(controls) => {
                boardControls = controls;
              }}
              onAddGroup={props.canEdit ? controller.addGroup : undefined}
            />
          </Match>
          <Match when={layoutKind() === 'timeline'}>
            <DatabaseTimelineView
              view={props.view}
              rows={rows()}
              columns={columns()}
              canEdit={props.canEdit}
              filtered={filtered()}
              onViewChange={
                !props.stored || props.canEdit ? props.onViewChange : undefined
              }
              rowPending={controller.rowPending}
              onOpen={openRecord}
              onCreate={canAddRows() ? records.createRow : undefined}
              onWrite={writeRowCell}
              onCompose={canAddRows() ? props.onComposeRecord : undefined}
              onDuplicate={canAddRows() ? records.duplicateRow : undefined}
              onRequestDelete={records.requestDelete}
              renderMentionValue={props.renderMentionValue}
            />
          </Match>
          <Match when={layoutKind() === 'table'}>
            <DatabaseTableView
              cellPending={cellPending}
              hasMoreRows={
                !props.tablePreview && props.source.pagination?.hasMore()
              }
              onLoadMore={() => {
                if (props.source.pagination?.hasMore())
                  void props.source.pagination.loadMore();
              }}
              onClearCells={
                props.canEdit
                  ? async (rowIds, columnIds) => {
                      if (!props.canEdit) return false;
                      const savedRows = rowIds
                        .map(draftRows.savedRowId)
                        .filter((id): id is string => id !== undefined);
                      const writable = columnIds.filter((id) =>
                        columns().some(
                          (column) =>
                            column.id === id &&
                            canEditCell(column) &&
                            column.nullable !== false
                        )
                      );
                      if (!savedRows.length || !writable.length) return true;
                      const result = await controller.save(
                        {
                          kind: 'clear',
                          rowIds: savedRows,
                          columnIds: writable,
                        },
                        { label: 'selected cells' }
                      );
                      const clearedProjects = columns().some(
                        (column) =>
                          writable.includes(column.id) &&
                          column.specificEntityType === 'INITIATIVE'
                      );
                      if (result.isOk() && clearedProjects)
                        props.onProjectReferencesChanged?.();
                      return result.isOk();
                    }
                  : undefined
              }
              name={props.name}
              rows={visibleGridRows()}
              preview={
                props.tablePreview && {
                  recordCount: rows().length,
                  blankRowId: draftRows.blankId(),
                  get footer() {
                    const preview = props.tablePreview;
                    if (!preview || rows().length === 0) return undefined;
                    return preview.renderFooter(
                      rows().length,
                      !!props.source.pagination?.hasMore()
                    );
                  },
                }
              }
              isUnsavedRow={draftRows.isUnsaved}
              onRowFocus={draftRows.setActive}
              onCellFocus={(cell) => {
                gridRows.setEditingRowId(
                  cell?.editing ? cell.rowId : undefined
                );
                // Others see a draft row's cell once it is saved.
                const rowId = cell && draftRows.savedRowId(cell.rowId);
                const endRowId = cell?.endRowId
                  ? draftRows.savedRowId(cell.endRowId)
                  : undefined;
                props.onCellFocus?.(
                  cell && rowId && (!cell.endRowId || endRowId)
                    ? { ...cell, rowId, endRowId }
                    : undefined
                );
              }}
              remoteUsers={props.remoteUsers}
              highlightRowId={records.highlightedRowId()}
              columns={columns()}
              columnOrder={columnLayout.columnOrder()}
              sort={props.view.query.sort ?? []}
              widths={columnLayout.widths()}
              onResizeColumn={
                props.onViewChange ? columnLayout.resizeColumn : undefined
              }
              wraps={columnLayout.wraps()}
              onWrapColumn={
                (!props.stored || props.canEdit) && props.onViewChange
                  ? columnLayout.wrapColumn
                  : undefined
              }
              canEdit={props.canEdit}
              pending={controller.pending()}
              addColumn={addColumn()}
              renderCell={renderCell}
              renderCellPreview={(row, column, wrap) => (
                <GridCellPreview
                  column={column()}
                  wrap={wrap()}
                  regularWeight={!!props.tablePreview}
                  value={rowValue(row(), column().id)}
                  rowCells={row().cells}
                  canEdit={props.canEdit}
                  renderMentionValue={props.renderMentionValue}
                />
              )}
              controlsRef={tableReady}
              titleColumnId={titleColumn(columns())?.id}
              renderRowName={(row) => (
                <RowName
                  row={row()}
                  column={titleColumn(columns())}
                  renderMentionValue={props.renderMentionValue}
                />
              )}
              onOpen={openRecord}
              onDuplicate={canAddRows() ? records.duplicateRow : undefined}
              onRequestDelete={records.requestDelete}
              relationTables={props.relationTables}
              columnCasts={props.columnCasts}
              onChangeColumnType={props.onChangeColumnType}
              onConvertColumn={props.onConvertColumn}
              onDeleteColumn={deleteColumn()}
              onReorderColumn={columnLayout.reorderColumn}
              onRenameColumn={props.onRenameColumn}
              onSort={columnLayout.sort}
              onMove={props.onViewChange ? columnLayout.moveColumn : undefined}
              onInsertColumn={
                props.canEdit && props.createColumn
                  ? (columnId, side) =>
                      fireAndForget(
                        columnLayout.insertColumn(columnId, side),
                        'database'
                      )
                  : undefined
              }
              emptyState={
                <Switch>
                  {/* A compact table says it in one row, sized like the
                      rows it stands in for; one you can edit has its
                      blank row instead. */}
                  <Match when={props.tablePreview && rows().length === 0}>
                    <CompactTableMessage>
                      {filtered()
                        ? 'No records match this view.'
                        : 'No records yet.'}
                      <Show when={filtered()}>
                        <Button
                          variant="ghost"
                          size="xs"
                          onClick={() => props.onClearConstraints?.()}
                        >
                          Clear filters
                        </Button>
                      </Show>
                    </CompactTableMessage>
                  </Match>
                  <Match
                    when={
                      rows().length === 0 &&
                      (filtered() || columns().length === 0)
                    }
                  >
                    <div class="py-5 pr-4 pl-14">
                      <p class="max-w-80 text-sm text-ink-muted">
                        {filtered()
                          ? 'No records match this view.'
                          : 'Add a column to get started.'}
                      </p>
                      <Show when={filtered()}>
                        <Button
                          variant="ghost"
                          size="xs"
                          class="mt-2 text-accent"
                          onClick={() => props.onClearConstraints?.()}
                        >
                          Clear filters
                        </Button>
                      </Show>
                    </div>
                  </Match>
                </Switch>
              }
            />
          </Match>
        </Switch>
        <Show when={records.selected()}>
          {(row) => {
            const savedRowId = () => draftRows.savedRowId(row().rowId);
            return (
              <RecordPanel
                row={row()}
                tableName={props.name}
                columns={columns()}
                canEdit={props.canEdit}
                pending={controller.pending()}
                outsideViewReason={
                  records.selectedPosition() < 0 &&
                  filtered() &&
                  !props.source.pagination?.hasMore()
                    ? `This record doesn’t match your filters. You can ${props.canEdit ? 'keep editing' : 'view'} it here.`
                    : undefined
                }
                saveError={recordSaveError(row().rowId)}
                onRetry={() => fireAndForget(records.retry(), 'database')}
                position={records.selectedPosition()}
                total={rows().length}
                renderCell={renderCell}
                renderMentionValue={props.renderMentionValue}
                onClose={records.closeRecord}
                onNavigate={records.navigate}
                returnFocus={records.returnFocus()}
                onRequestDelete={() => records.requestDelete(row().rowId)}
                onCopyLink={
                  props.onCopyRecordLink && savedRowId()
                    ? () => {
                        const id = savedRowId();
                        if (id) props.onCopyRecordLink?.(id);
                      }
                    : undefined
                }
                onShare={props.onShareRecord}
              />
            );
          }}
        </Show>
        <DeleteDialog
          open={!!records.deleteTarget()}
          onOpenChange={(open) => {
            if (!open) records.cancelDelete();
          }}
          title="Delete record?"
          pending={controller.pending()}
          onDelete={() => {
            const target = records.deleteTarget();
            if (target)
              fireAndForget(records.deleteRow(target.rowId), 'database');
          }}
          onCloseAutoFocus={(event) => {
            const target = records.deleteDialogReturnFocus();
            if (!target) return;
            event.preventDefault();
            target.focus();
          }}
          body={
            <>
              <Show when={records.deleteTarget()}>
                {(target) => (
                  <p class="break-words">
                    “
                    <RowName
                      row={target().row}
                      column={titleColumn(columns())}
                      renderMentionValue={props.renderMentionValue}
                    />
                    ” will be deleted.
                  </p>
                )}
              </Show>
              <Show when={records.deletionError()}>
                <p role="alert" class="mt-2 text-failure-ink">
                  {records.deletionError()}
                </p>
              </Show>
            </>
          }
        />
      </div>
    </>
  );
}
