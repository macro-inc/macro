import '../../../../index.css';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { FloatRegionHost } from '@components/app/mobile/float-regions/FloatRegionHost';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import type { EntityData } from '@entity';
import { queryClient } from '@queries/client';
import { Route, Router } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Button } from '@ui';
import { createSignal, type JSX, onMount, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { CrmMergeSelectionButton, recordMerge } from '../../crm-merge';
import { CrmWorkspaceView } from '../../views/crm-workspace';
import { CrmEmptyState } from '../../views/empty-state';
import { openedRow, WithSoupListKeys } from './soup-list-keys';
import {
  authority,
  createdRecords,
  navigate,
  openRecord,
  recordDisposals,
  recordMounts,
  selectedIds,
  setSelectedIds,
} from './workspace-adapters';

applyTheme('macro-light');
document.documentElement.dataset.touchDevice = String(isTouchDevice());
const params = new URLSearchParams(location.search);
if (params.has('collapsed'))
  localStorage.setItem('macro:pref:view-sidebar:collapsed:crm', 'true');
// `keys` mounts the Soup list's keys, the selection's Merge and a list grid.
const keys = params.has('keys');

const selectedCompanies = () =>
  selectedIds().map(
    (id) =>
      ({
        type: 'crm_company',
        id,
        name: id,
        hidden: false,
        domains: [],
      }) as unknown as EntityData
  );

function MaybeSoupListKeys(props: { children: JSX.Element }) {
  return keys ? (
    <WithSoupListKeys>{props.children}</WithSoupListKeys>
  ) : (
    props.children
  );
}

function Fixture() {
  authority.setSession('fixture-viewer');
  const [failed, setFailed] = createSignal(false);
  const refresh = async () => {
    try {
      await authority.refresh();
      setFailed(false);
    } catch {
      setFailed(true);
    }
  };
  onMount(() => {
    fireAndForget(refresh(), 'crm.access.fixture');
  });
  return (
    <main class="flex h-dvh flex-col bg-panel text-ink">
      <MaybeSoupListKeys>
        <div class="flex shrink-0 flex-wrap items-center gap-2 border-b border-edge-muted p-3">
          <Button onClick={refresh}>Check access</Button>
          <Button onClick={() => navigate('active')}>Open records route</Button>
          <Button onClick={() => navigate('pipeline:shared')}>
            Open shared pipeline
          </Button>
          <Button onClick={openRecord}>Open record route</Button>
          <Button onClick={() => setSelectedIds(['company-a', 'company-b'])}>
            Select two companies
          </Button>
          <Show when={selectedIds().length > 0}>
            <p>{selectedIds().length} selected</p>
            <Show when={keys}>
              <CrmMergeSelectionButton
                selected={selectedCompanies()}
                onMerged={() => {}}
              />
            </Show>
          </Show>
          <Show when={failed()}>
            <p role="alert">Access could not be refreshed</p>
          </Show>
        </div>
        <output hidden data-testid="record-mounts">
          {recordMounts()}
        </output>
        <output hidden data-testid="record-disposals">
          {recordDisposals()}
        </output>
        <output hidden data-testid="opened-row">
          {openedRow()}
        </output>
        <output hidden data-testid="merge-open">
          {String(recordMerge.open())}
        </output>
        <output hidden data-testid="created-records">
          {JSON.stringify(createdRecords())}
        </output>
        <div class="flex min-h-0 flex-1">
          <CrmWorkspaceView>
            {() => (
              <Show when={!params.has('no-team')} fallback={<CrmEmptyState />}>
                <div class="p-6 pt-[max(1.5rem,var(--mobile-content-inset-top,0px))]">
                  <h1 class="text-xl font-semibold">Company records</h1>
                  <p>Private record content</p>
                  <Show when={keys}>
                    <div role="grid" aria-label="Companies" tabIndex={0} />
                  </Show>
                </div>
              </Show>
            )}
          </CrmWorkspaceView>
        </div>
        <FloatRegionHost />
      </MaybeSoupListKeys>
    </main>
  );
}
render(
  () => (
    <Router
      root={(props) => (
        <QueryClientProvider client={queryClient}>
          {props.children}
        </QueryClientProvider>
      )}
    >
      <Route path="*all" component={Fixture} />
    </Router>
  ),
  document.getElementById('root')!
);
