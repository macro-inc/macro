import {
  beginInteraction,
  TraceFlow,
  usePending,
} from '@app/observability/flow';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { getPermissions } from '@core/component/SharePermissions';
import { toast } from '@core/component/Toast/Toast';
import { ShareTrigger } from '@core/component/TopBar/ShareButton';
import {
  openShareModal,
  type ShareModalInput,
  useShareModal,
} from '@core/component/TopBar/shareModal';
import { fireAndForget } from '@core/util/fireAndForget';
import PlusIcon from '@icon/system/regular/plus.svg';
import { queryReadyGate } from '@queries/gate';
import { storageServiceClient } from '@service-storage/client';
import {
  crmAccessAllowed,
  crmAccessState,
} from '@service-storage/crm-access-authority';
import type { DatabaseView } from '@service-storage/generated/schemas/databaseView';
import { useQueryClient } from '@tanstack/solid-query';
import { Button } from '@ui';
import {
  createMemo,
  createSignal,
  type JSX,
  onMount,
  Show,
  Suspense,
} from 'solid-js';
import { match } from 'ts-pattern';
import {
  DatabaseLinkValue,
  DatabaseMentionValue,
  DatabaseTextEditor,
  DatabaseTextValue,
} from '../block-database/database-mentions';
import {
  DatabasePageRecords,
  SingleTableToolbar,
} from '../block-database/database-page-controls';
import {
  createDatabaseProjectNavigation,
  refreshReferencedProjects,
} from '../block-database/navigation-adapter';
import { APP_ENTITY_PROPERTY_HOST } from '../block-database/queries/entity-property-definitions';
import { useEntityPropertySync } from '../block-database/queries/entity-property-sync';
import { DatabaseProvider, useDatabase } from '../database/context/database';
import type { CardMove } from '../database/core/board-moves';
import type { DatabaseEntityType } from '../database/core/column-inference';
import type { DatabaseCellValue } from '../database/core/database-view';
import { newViewNeedsColumn } from '../database/core/view-creation';
import type { ViewChange } from '../database/core/view-state';
import { boardLayout, timelineLayout } from '../database/core/views';
import {
  createViewFailureNotifier,
  type DatabaseOpFailure,
} from '../database/core/write-failure';
import type { DatabaseRecordsActions } from '../database/primitives/record-actions';
import { DatabaseRecords } from '../database/views/database-records';
import type { BoardPositions } from '../database-shared/board-positions';
import { CrmListSkeleton } from './components/list-state';
import { StageRequirementsDialog } from './components/stage-requirements-dialog';
import {
  canAddPipelineEntries,
  canEditPipeline,
  isTrackedPipeline,
  type Pipeline,
} from './core/pipeline';
import { copyCrmPipelineLink } from './navigation-adapter';
import { PipelineAddEntry } from './pipeline-add-entry';
import { PipelineMentionPicker } from './pipeline-mention-picker';
import { PipelineRecordMentionValue } from './pipeline-record-mention';
import { usePipelineViewState } from './pipeline-view-state';
import {
  createPipelinePoll,
  createPipelineWrites,
} from './primitives/pipeline-poll';
import { crmKeys } from './queries/keys';
import { createPipelineApi } from './queries/pipeline-data';
import {
  createPipelineViews,
  type PipelineViews,
  usePipelinePositionsQuery,
  usePipelineTableQuery,
} from './queries/pipeline-views';
import { useStageRequirements } from './queries/stage-requirements';
import { AddPipelineRecordDialog } from './views/add-pipeline-record';

/** Pipelines supply their own identity and owner to the existing share dialog. */
function pipelineShareInput(
  pipeline: Pipeline,
  copyLink: () => Promise<boolean>
): ShareModalInput {
  return {
    id: pipeline.id,
    blockAlias: 'pipeline',
    itemType: 'crm_pipeline',
    name: pipeline.name,
    owner: pipeline.userId,
    userPermissions: getPermissions(pipeline.grant),
    copyLink,
  };
}

export async function sharePipeline(pipeline: Pipeline) {
  await openShareModal(
    pipelineShareInput(pipeline, () => copyCrmPipelineLink(pipeline.id))
  ).closed;
}

export function PipelineShare(props: {
  pipeline: Pipeline;
  /** Resolves to whether the link was copied; the copy button checks in place. */
  onCopyLink(): Promise<boolean>;
}) {
  const openShare = useShareModal(() =>
    pipelineShareInput(props.pipeline, props.onCopyLink)
  );
  return (
    <ShareTrigger
      id={props.pipeline.id}
      blockType="pipeline"
      onClick={openShare}
      copyLink={props.onCopyLink}
    />
  );
}

/** The CRM adapter supplies authorized data to the reusable records UI. */
export function PipelineDatabaseEditor(props: {
  pipeline: Pipeline;
  actions?: JSX.Element;
  onOpenRecord?(
    record: { type: 'company' | 'contact'; id: string },
    event?: MouseEvent | KeyboardEvent
  ): void;
}) {
  return (
    <div
      class="@container/database flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-canvas-base text-ink"
      style={{ '--database-title-column-width': '18rem' }}
    >
      <Suspense fallback={<CrmListSkeleton label="Loading pipeline" />}>
        <Show when={props.pipeline.id} keyed>
          {(_id) => (
            <PipelineRecords
              pipeline={props.pipeline}
              actions={props.actions}
              onOpenRecord={props.onOpenRecord}
            />
          )}
        </Show>
      </Suspense>
    </div>
  );
}

function PipelineRecords(props: {
  pipeline: Pipeline;
  actions?: JSX.Element;
  onOpenRecord?(
    record: { type: 'company' | 'contact'; id: string },
    event?: MouseEvent | KeyboardEvent
  ): void;
}) {
  const writes = createPipelineWrites();
  const deps = {
    storage: {
      ...storageServiceClient,
      applyCrmPipelineOps: (
        ...request: Parameters<typeof storageServiceClient.applyCrmPipelineOps>
      ) => writes.track(storageServiceClient.applyCrmPipelineOps(...request)),
    },
    client: useQueryClient(),
  };
  const openProjectMention = createDatabaseProjectNavigation();
  const tableQuery = usePipelineTableQuery(deps, props.pipeline);
  const views = createPipelineViews(deps, props.pipeline);
  const reportViewFailure = createViewFailureNotifier((message, options) =>
    toast.failure(message, options)
  );
  const storedViews = () =>
    queryReadyGate(tableQuery) ? tableQuery.data.views : [];
  const {
    setSelectedViewId,
    selectedView,
    view,
    changeView: applyViewChange,
  } = usePipelineViewState(
    props.pipeline,
    storedViews,
    () =>
      queryReadyGate(tableQuery)
        ? tableQuery.data.columns.map((column) => column.column.id)
        : undefined,
    (stored, change) => {
      fireAndForget(
        views.update(stored, change).mapErr(reportViewFailure),
        'crm'
      );
    }
  );
  // A personal view changes in this call, so the rows read starts inside it.
  const changeView = (change: ViewChange) => {
    if (!change.query) return applyViewChange(change);
    const interaction = beginInteraction('crm.pipeline.query_change', {
      attributes: { 'crm.pipeline_id': props.pipeline.id },
    });
    try {
      interaction.span.run(() => applyViewChange(change));
    } finally {
      interaction.end();
    }
  };
  const positions = usePipelinePositionsQuery(deps, props.pipeline.id, () => {
    const stored = selectedView();
    return stored?.layout.kind === 'board' ? stored.id : undefined;
  });
  const boardPositions: BoardPositions = {
    get viewId() {
      return view().id;
    },
    state: () => {
      if (!selectedView()) return { kind: 'ready', positions: [] };
      if (queryReadyGate(positions))
        return { kind: 'ready', positions: positions.data };
      if (positions.isError)
        return {
          kind: 'failed',
          retry: () => {
            fireAndForget(positions.refetch(), 'crm');
          },
        };
      return { kind: 'loading' };
    },
    // The server moves cards only on stored boards.
    get move() {
      const stored = selectedView();
      return stored
        ? (move: CardMove) => views.moveCard(stored, move)
        : undefined;
    },
  };
  const canEdit = () => canEditPipeline(props.pipeline);
  const canAddRows = () =>
    canAddPipelineEntries(props.pipeline, crmAccessAllowed());
  const canAddRecords = () => canAddRows() && isTrackedPipeline(props.pipeline);
  const recordEntityType = () =>
    props.pipeline.recordType === 'company' ? 'COMPANY' : 'CONTACT';
  const openTitleMention = (
    id: string,
    entityType: DatabaseEntityType,
    event?: MouseEvent | KeyboardEvent
  ) => {
    if (entityType === 'COMPANY')
      props.onOpenRecord?.({ type: 'company', id }, event);
    else if (entityType === 'CONTACT')
      props.onOpenRecord?.({ type: 'contact', id }, event);
  };
  const api = createPipelineApi(deps, () => props.pipeline);
  const [composing, setComposing] =
    createSignal<Record<string, DatabaseCellValue>>();
  const rowsQuery = createMemo(() => JSON.stringify(view().query));
  return (
    <StaticMarkdownContext>
      <TraceFlow
        name="crm.pipeline.records"
        key={rowsQuery}
        attributes={{ 'crm.pipeline_id': props.pipeline.id }}
      >
        <DatabaseProvider
          api={api}
          tableId={props.pipeline.tableId}
          view={view()}
          capabilities={{
            editRows: canEdit(),
            addRows: canAddRows(),
            editColumns: canEdit(),
          }}
        >
          <PipelineRefresh
            pipelineId={props.pipeline.id}
            writing={writes.writing}
          />
          <PipelineRowsPending />
          <DatabasePageRecords>
            <DatabaseRecords
              entityPropertyHost={APP_ENTITY_PROPERTY_HOST}
              filterFromColumns
              contentClass="mx-4 mb-4 mt-1 rounded-xl border border-edge-muted touch:m-0 touch:rounded-none touch:border-0"
              view={view()}
              stored={!!selectedView()}
              onViewChange={changeView}
              onClearConstraints={() =>
                changeView({ query: { ...view().query, filter: null } })
              }
              boardPositions={boardPositions}
              onComposeRecord={canAddRecords() ? setComposing : undefined}
              renderTextEditor={(editor) => <DatabaseTextEditor {...editor} />}
              renderTextValue={(value) => <DatabaseTextValue value={value} />}
              renderLinkValue={(url) => <DatabaseLinkValue url={url} />}
              renderMentionPicker={(picker) => (
                <PipelineMentionPicker {...picker} />
              )}
              renderMentionValue={(id, entityType) => (
                <Show
                  when={
                    isTrackedPipeline(props.pipeline) &&
                    entityType === recordEntityType()
                  }
                  fallback={
                    <DatabaseMentionValue id={id} entityType={entityType} />
                  }
                >
                  <PipelineRecordMentionValue
                    pipelineId={props.pipeline.id}
                    id={id}
                    entityType={recordEntityType()}
                  />
                </Show>
              )}
              onOpenProjectMention={openProjectMention}
              onProjectReferencesChanged={refreshReferencedProjects}
              onOpenTitleMention={
                isTrackedPipeline(props.pipeline) && props.onOpenRecord
                  ? openTitleMention
                  : undefined
              }
              renderToolbar={(actions) => (
                <PipelineToolbar
                  views={views}
                  storedViews={storedViews()}
                  view={view()}
                  selectedViewId={selectedView()?.id}
                  canEdit={canEdit()}
                  canAddRecords={canAddRecords()}
                  pipeline={props.pipeline}
                  composing={composing()}
                  onCompose={setComposing}
                  onSelectView={setSelectedViewId}
                  onChangeView={changeView}
                  onViewFailure={reportViewFailure}
                  actions={actions}
                  pipelineActions={props.actions}
                />
              )}
            />
          </DatabasePageRecords>
        </DatabaseProvider>
      </TraceFlow>
    </StaticMarkdownContext>
  );
}

/** The database toolbar over a pipeline's one table: its views and record controls. */
function PipelineToolbar(props: {
  views: PipelineViews;
  storedViews: DatabaseView[];
  view: DatabaseView;
  selectedViewId: string | undefined;
  canEdit: boolean;
  /** Whether Add deal or Add contact may open its form. */
  canAddRecords: boolean;
  pipeline: Pipeline;
  /** The new record's starting values while its form is open. */
  composing: Record<string, DatabaseCellValue> | undefined;
  onCompose: (values: Record<string, DatabaseCellValue> | undefined) => void;
  onSelectView: (id: string | undefined) => void;
  onChangeView: (change: ViewChange) => void;
  onViewFailure: (failure: DatabaseOpFailure) => void;
  actions: DatabaseRecordsActions;
  pipelineActions?: JSX.Element;
}) {
  const database = useDatabase();
  const requirements = useStageRequirements(
    { storage: storageServiceClient, client: useQueryClient() },
    props.pipeline.id
  );
  const [configuring, setConfiguring] = createSignal(false);
  const tracked = () =>
    isTrackedPipeline(props.pipeline) ? props.pipeline : undefined;
  const columns = () => database.data.rows.columns();
  // A column added with a board shows once the table is read again.
  const refreshColumns = () => {
    database.data.rows.refresh('refresh');
  };
  return (
    <SingleTableToolbar
      columns={columns()}
      views={props.storedViews}
      view={props.view}
      selectedViewId={props.selectedViewId}
      canEdit={props.canEdit}
      onSelectView={props.onSelectView}
      onChangeView={props.onChangeView}
      onViewFailure={props.onViewFailure}
      restoreSelectionOnDeleteFailure
      onCreateView={(created) =>
        props.views.create(props.view, created, columns()).map((view) => {
          props.onSelectView(view.id);
          if (newViewNeedsColumn(created)) refreshColumns();
        })
      }
      onRenameView={(target, name) =>
        props.views.update(target, { name }).map(() => undefined)
      }
      onShowViewAs={(target, shown) =>
        match(shown)
          .with({ kind: 'table' }, () =>
            props.views
              .update(target, { layout: { kind: 'table', columns: [] } })
              .map(() => undefined)
          )
          .with({ kind: 'board', groupBy: { kind: 'column' } }, ({ groupBy }) =>
            props.views
              .update(target, {
                layout: boardLayout(groupBy.columnId, columns()),
              })
              .map(() => undefined)
          )
          .with({ kind: 'board', groupBy: { kind: 'new-status' } }, () =>
            props.views
              .showAsBoardWithStatusColumn(target, columns())
              .map(refreshColumns)
          )
          .with({ kind: 'timeline', range: { kind: 'column' } }, ({ range }) =>
            props.views
              .update(target, {
                layout: timelineLayout(range.columnId, columns()),
              })
              .map(() => undefined)
          )
          .with({ kind: 'timeline', range: { kind: 'new-column' } }, () =>
            props.views
              .showAsTimelineWithTimeRangeColumn(target, columns())
              .map(refreshColumns)
          )
          .exhaustive()
      }
      onDeleteView={(target) => props.views.remove(target)}
      actions={
        <>
          <Show when={!tracked()}>
            <PipelineAddEntry
              canEdit={props.canEdit}
              accessState={crmAccessState()}
              onCreate={() =>
                fireAndForget(props.actions.createRecord(), 'crm')
              }
            />
          </Show>
          <Show when={props.canEdit && tracked()}>
            <Button
              variant="secondary"
              disabled={!queryReadyGate(requirements.query)}
              onClick={() => setConfiguring(true)}
            >
              Stage requirements
            </Button>
            <Show when={configuring()}>
              <StageRequirementsDialog
                columns={columns()}
                rules={
                  queryReadyGate(requirements.query)
                    ? requirements.query.data
                    : []
                }
                onSave={requirements.save}
                onClose={() => setConfiguring(false)}
              />
            </Show>
            <Show when={props.canAddRecords}>
              <Button variant="secondary" onClick={() => props.onCompose({})}>
                <PlusIcon class="size-4" />
                {props.pipeline.recordType === 'company'
                  ? 'Add deal'
                  : 'Add contact'}
              </Button>
            </Show>
          </Show>
          <Show when={tracked()}>
            {(pipeline) => (
              <Show when={props.canAddRecords && props.composing} keyed>
                {(initialValues) => (
                  <AddPipelineRecordDialog
                    pipeline={pipeline()}
                    columns={columns()}
                    initialValues={initialValues}
                    requirements={
                      queryReadyGate(requirements.query)
                        ? requirements.query.data
                        : undefined
                    }
                    requirementsLoading={requirements.query.isPending}
                    requirementsError={
                      !queryReadyGate(requirements.query) &&
                      requirements.query.isError
                    }
                    onCreate={props.actions.createRow}
                    onClose={() => props.onCompose(undefined)}
                    renderTextEditor={(editor) => (
                      <DatabaseTextEditor {...editor} />
                    )}
                    renderTextValue={(value) => (
                      <DatabaseTextValue value={value} />
                    )}
                    renderLinkValue={(url) => <DatabaseLinkValue url={url} />}
                    renderMentionPicker={(picker) => (
                      <PipelineMentionPicker {...picker} />
                    )}
                    renderMentionValue={(id, entityType) => (
                      <DatabaseMentionValue id={id} entityType={entityType} />
                    )}
                  />
                )}
              </Show>
            )}
          </Show>
          {props.pipelineActions}
        </>
      }
    />
  );
}

/** Times the rows a sort or filter shows, until they replace the last ones. */
function PipelineRowsPending() {
  const rows = useDatabase().data.rows;
  usePending('database.rows', () => rows.loading() || rows.refreshing());
  return null;
}

/** CRM owns the polling subscription; the shared source owns invalidation. */
function PipelineRefresh(props: {
  pipelineId: string;
  writing: () => boolean;
}) {
  const database = useDatabase();
  const client = useQueryClient();
  onMount(() => createPipelinePoll(database.data.rows, props.writing));
  useEntityPropertySync({
    columns: () => database.data.rows.columns(),
    rows: () => database.data.rows.snapshot()?.rows ?? [],
    onRefresh: () => {
      if (!props.writing()) {
        // Mark the cached pipeline schema stale so tableAt() awaits the fresh
        // hydrated target options/status even when table.version did not move.
        fireAndForget(
          client.invalidateQueries({
            queryKey: crmKeys.pipelineSchema(props.pipelineId).queryKey,
            refetchType: 'none',
          }),
          'crm'
        );
        database.data.rows.refresh('refresh');
      }
    },
  });
  return null;
}
