import '../../../src/index.css';
import {
  type CrmContext,
  CrmProvider,
} from '@app/features/crm/context/crm-context';
import type {
  PipelinesSource,
  PipelineTransfer,
} from '@app/features/crm/context/pipelines';
import type { Pipeline } from '@app/features/crm/core/pipeline';
import { PipelineView } from '@app/features/crm/views/pipeline';
import {
  SplitPanelContext,
  type SplitPanelContextType,
} from '@components/app/split-layout/context';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createSignal, Show } from 'solid-js';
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
            <PipelineView
              pipeline={pipeline}
              source={source}
              crmAccessAllowed
              Editor={(editor) => (
                <div class="flex items-center gap-2 p-4 text-sm">
                  Entries {editor.actions}
                </div>
              )}
              Sharing={() => null}
              onCopyLink={async () => true}
              onTrashed={() => setTrashed(true)}
              transfer={{
                source: transfer,
                downloadCsv: async () => ({ saved: true }),
              }}
            />
          </Show>
        </CrmProvider>
      </SplitPanelContext.Provider>
    </div>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');
render(() => <PipelineActionsFocusFixture />, root);
