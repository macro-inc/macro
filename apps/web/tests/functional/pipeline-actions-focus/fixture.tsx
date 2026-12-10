import '../../../src/index.css';
import { MobileListLayout } from '@app/components/view-shell/MobileListLayout';
import { SingleTableToolbar } from '@app/features/block-database/database-page-controls';
import { CrmMobileTabs } from '@app/features/crm/components/crm-mobile-tabs';
import {
  type CrmContext,
  CrmProvider,
} from '@app/features/crm/context/crm-context';
import type {
  PipelinesSource,
  PipelineTransfer,
} from '@app/features/crm/context/pipelines';
import { pipelineTab } from '@app/features/crm/core/navigation';
import type { Pipeline } from '@app/features/crm/core/pipeline';
import { PipelineView } from '@app/features/crm/views/pipeline';
import type { DatabaseViewColumn } from '@app/features/database/core/database-view';
import { allRecordsView } from '@app/features/database/core/views';
import {
  SplitPanelContext,
  type SplitPanelContextType,
} from '@components/app/split-layout/context';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { DatabaseView } from '@service-storage/generated/schemas/databaseView';
import { okAsync } from 'neverthrow';
import { createSignal, type JSX, Show } from 'solid-js';
import { render } from 'solid-js/web';

const pipeline: Pipeline = {
  id: 'pipeline-1',
  teamId: 'team-1',
  name: 'Renewals',
  userId: 'user-1',
  recordType: 'contact',
  databaseId: 'database-1',
  tableId: 'table-1',
  primaryColumnId: 'record',
  sharing: 'private',
  grant: 'owner',
  createdAt: '2026-12-01T00:00:00.000Z',
  trashedAt: null,
};

const source: PipelinesSource = {
  pipelines: () => [pipeline],
  loading: () => false,
  error: () => false,
  readAt: () => 0,
  refresh: async () => {},
  create: async () => pipeline,
  rename: async () => {},
  trash: async () => {},
};

const transfer: PipelineTransfer = {
  readTable: async () => ({ columns: [], rows: [] }),
  describeRecords: async () => new Map(),
  resolveRecords: async () => new Map(),
  insertRows: async () => {},
  refresh: async () => {},
};

const columns: DatabaseViewColumn[] = [
  {
    id: 'record',
    name: 'Contact',
    dataType: 'ENTITY',
    specificEntityType: 'CONTACT',
    isMultiSelect: false,
    options: [],
    writable: true,
    primary: true,
  },
  {
    id: 'stage',
    name: 'Stage',
    dataType: 'SELECT_STRING',
    isMultiSelect: false,
    options: [{ id: 'lead', label: 'Lead', color: null }],
    writable: true,
  },
];

const allRecords = allRecordsView({
  id: pipeline.tableId,
  database_id: pipeline.databaseId,
});

const boardView: DatabaseView = {
  ...allRecords,
  id: 'board-view',
  name: 'Board view',
  layout: {
    kind: 'board',
    title: 'record',
    groupBy: 'stage',
    lanes: [],
    cardFields: [],
    hideEmptyLanes: false,
  },
};

/** The pipeline's real view toolbar over views kept in memory. */
function PipelineToolbar(props: { actions: JSX.Element }) {
  const [views, setViews] = createSignal([boardView]);
  const [selectedId, setSelectedId] = createSignal<string>();
  const view = () =>
    views().find((stored) => stored.id === selectedId()) ?? allRecords;

  return (
    <SingleTableToolbar
      columns={columns}
      views={views()}
      view={view()}
      selectedViewId={selectedId()}
      canEdit
      onSelectView={setSelectedId}
      onChangeView={() => {}}
      onCreateView={(created) => {
        const id = `view-${views().length + 1}`;
        setViews((current) => [
          ...current,
          { ...allRecords, id, name: created.name },
        ]);
        setSelectedId(id);
        return okAsync(undefined);
      }}
      onRenameView={() => okAsync(undefined)}
      onDeleteView={() => okAsync(undefined)}
      onShowViewAs={() => okAsync(undefined)}
      actions={props.actions}
    />
  );
}

const crmContext = new Proxy<Partial<CrmContext>>(
  { phoneNumbers: () => ({ enabled: true, loading: false }) },
  {
    get(target, prop, receiver) {
      if (Reflect.has(target, prop)) return Reflect.get(target, prop, receiver);
      throw new Error(`Unexpected CrmContext access: ${String(prop)}`);
    },
  }
) as CrmContext;

function PipelineActionsFocusFixture() {
  document.documentElement.dataset.touchDevice = String(isTouchDevice());
  const [trashed, setTrashed] = createSignal(false);
  let panel: HTMLDivElement | undefined;
  const split: Partial<SplitPanelContextType> = {
    panelRef: () => panel ?? null,
  };

  return (
    <div
      ref={panel}
      tabIndex={-1}
      data-testid="split"
      class="flex h-screen flex-col bg-panel text-ink"
    >
      <button type="button" class="m-2 self-start text-sm">
        Create
      </button>
      <SplitPanelContext.Provider value={split as SplitPanelContextType}>
        <CrmProvider value={crmContext}>
          <Show
            when={!trashed()}
            fallback={<h1 class="p-4 text-sm font-semibold">Companies</h1>}
          >
            <MobileListLayout
              header={
                <CrmMobileTabs
                  active={pipelineTab(pipeline.id)}
                  canAccess
                  pipelines={[pipeline]}
                  lists={[]}
                  onNavigate={() => {}}
                />
              }
            >
              <PipelineView
                pipeline={pipeline}
                source={source}
                crmAccessAllowed
                Editor={(editor) => (
                  <PipelineToolbar actions={editor.actions} />
                )}
                Sharing={() => null}
                onCopyLink={async () => true}
                onTrashed={() => setTrashed(true)}
                transfer={{
                  source: transfer,
                  downloadCsv: async () => ({ saved: true }),
                }}
              />
            </MobileListLayout>
          </Show>
        </CrmProvider>
      </SplitPanelContext.Provider>
    </div>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');
render(() => <PipelineActionsFocusFixture />, root);
