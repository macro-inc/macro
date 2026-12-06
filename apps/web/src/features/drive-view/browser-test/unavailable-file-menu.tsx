import '@fontsource-variable/inter';
import '@app/index.css';
import { entityDetailTarget } from '@app/components/entity-detail/entity-detail-target';
import { UnloadedFileSplitHeader } from '@app/components/entity-detail/FileSplitHeader';
import { ViewBreadcrumbs } from '@app/components/view-shell';
import { GlobalBulkEditEntityModal } from '@app/features/entity/bulk-edit/BulkEditEntityModal';
import { HomeUnavailableBreadcrumb } from '@app/features/home/components/HomeEntityDetailRouteView';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { GlobalAppStateProvider } from '@components/app/GlobalAppState';
import { SplitHeaderScope } from '@components/app/SplitHeaderScope';
import {
  SplitPanelContext,
  type SplitPanelContextType,
} from '@components/app/split-layout/context';
import { QuickAccessContextProvider } from '@core/context/quickAccess/context';
import type {
  Bucket,
  ItemForBucket,
  ItemsForBuckets,
  QuickAccessContextValue,
  QuickAccessItem,
  QuickAccessList,
  QuickAccessListOptions,
} from '@core/context/quickAccess/types';
import { UserContextProvider } from '@core/context/user';
import type { BlockOrchestrator } from '@core/orchestrator';
import { ThrownResultError } from '@core/util/result';
import type { NotificationSource } from '@notifications';
import { queryClient } from '@queries/client';
import {
  documentAccessLevelQueryOptions,
  documentMetadataQueryOptions,
} from '@queries/storage/document-metadata';
import { MutationUndoProvider } from '@queries/undo';
import type { DocumentMetadata } from '@service-storage/generated/schemas/documentMetadata';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createSignal, Match, Switch } from 'solid-js';
import { createStore } from 'solid-js/store';
import { render } from 'solid-js/web';
import { DriveUnavailableBreadcrumb } from '../components/DriveDetailView';
import {
  FileDetailLoadGate,
  FileDetailUnavailableHeader,
} from '../components/FileDetail';

const search = new URLSearchParams(location.search);
const host = search.get('host') ?? 'drive';
const kind = search.get('kind') === 'image' ? 'image' : 'pdf';
const DOCUMENT_ID = `damaged-${kind}`;
const METADATA: DocumentMetadata = {
  documentId: DOCUMENT_ID,
  documentName: kind === 'image' ? 'Damaged photo' : 'Damaged scan',
  documentVersionId: 1,
  fileType: kind === 'image' ? 'png' : 'pdf',
  owner: 'macro|owner@example.com',
};

function emptyList<T extends QuickAccessItem>(): QuickAccessList<T> {
  return {
    items: () => [],
    totalCount: () => 0,
    hasMore: () => false,
    isLoading: () => false,
    isLoadingMore: () => false,
    error: () => undefined,
    loadMore: async () => {},
  };
}

// The menu looks the file up here first and falls back to its own id and name.
function useList(): QuickAccessList;
function useList<B extends Bucket>(
  bucket: B
): QuickAccessList<ItemForBucket<B>>;
function useList<B extends Bucket[]>(
  ...buckets: B
): QuickAccessList<ItemsForBuckets<B>>;
function useList<const B extends readonly Bucket[]>(
  options: QuickAccessListOptions<B>
): QuickAccessList<ItemForBucket<B[number]>>;
function useList(): QuickAccessList {
  return emptyList();
}

const QUICK_ACCESS: QuickAccessContextValue = {
  useList,
  usesRecordSelection: () => false,
  usesSearchProjection: () => false,
  isLoading: () => false,
  refresh: () => {},
  getById: () => undefined,
  interactionForUser: () => undefined,
};

/**
 * A file whose load fails, in each host's header for a file that can't be
 * shown: Drive's and Home's desktop breadcrumbs, and the touch header of a
 * file shown beside its list. The file's metadata and its owner's access are
 * already cached, as a Drive or Home row leaves them; every request fails.
 */
function Fixture() {
  queryClient.setQueryData(
    documentMetadataQueryOptions(DOCUMENT_ID).queryKey,
    METADATA
  );
  queryClient.setQueryData(
    documentAccessLevelQueryOptions(DOCUMENT_ID).queryKey,
    'owner'
  );
  const [content, setContent] = createSignal({
    type: 'component',
    id: 'drive',
  });
  const [displayName, setDisplayName] = createSignal('');
  const [layoutRefs, setLayoutRefs] = createStore<
    SplitPanelContextType['layoutRefs']
  >({});
  const [titleFileMenuRef, setTitleFileMenuRef] =
    createSignal<HTMLDivElement>();
  const [titleFileMenuTrigger, setTitleFileMenuTrigger] =
    createSignal<() => void>();
  const [titleFileMenuActions, setTitleFileMenuActions] =
    createSignal<ReturnType<SplitPanelContextType['titleFileMenuActions']>>();
  const panel = {
    handle: {
      id: 'fixture-split',
      content,
      setContent,
      displayName,
      setDisplayName,
      isPopover: () => false,
    },
    splitHotkeyScope: 'fixture-split',
    isPanelActive: () => true,
    panelRef: () => null,
    layoutRefs,
    setLayoutRefs,
    mobileHeaderOwner: createSignal<symbol>(),
    titleFileMenuRef,
    setTitleFileMenuRef,
    titleFileMenuTrigger,
    setTitleFileMenuTrigger,
    titleFileMenuActions,
    setTitleFileMenuActions,
  } as unknown as SplitPanelContextType;
  const target = entityDetailTarget.document({
    id: DOCUMENT_ID,
    fileType: kind,
    fallbackName: METADATA.documentName,
  });

  const gate = () => (
    <FileDetailLoadGate
      documentId={DOCUMENT_ID}
      entityType={kind}
      label={kind === 'image' ? 'image' : 'PDF'}
      offersDownload={kind === 'pdf'}
      recover={async () => {}}
      load={() =>
        Promise.reject(
          new ThrownResultError([
            { code: 'NETWORK_ERROR', message: 'The file could not be read' },
          ])
        )
      }
    >
      {() => <div>Loaded</div>}
    </FileDetailLoadGate>
  );

  return (
    <QueryClientProvider client={queryClient}>
      <UserContextProvider>
        <QuickAccessContextProvider value={QUICK_ACCESS}>
          <GlobalAppStateProvider
            // The menu reads who the viewer muted.
            notificationSource={
              {
                mutedEntities: () => [],
                notificationsByEntity: () => ({}),
                subscribe: () => () => {},
              } as unknown as NotificationSource
            }
            blockOrchestrator={{} as BlockOrchestrator}
          >
            <MutationUndoProvider>
              <AnalyticsContextProvider>
                <PosthogProvider>
                  <SplitPanelContext.Provider value={panel}>
                    <div class="flex h-screen flex-col bg-panel text-ink">
                      <Switch>
                        <Match when={host === 'touch'}>
                          <SplitHeaderScope.Pane>
                            <FileDetailUnavailableHeader
                              value={() => (
                                <UnloadedFileSplitHeader
                                  blockType={kind}
                                  documentId={DOCUMENT_ID}
                                  fallbackName={METADATA.documentName}
                                  onClose={() => {}}
                                />
                              )}
                            >
                              {gate()}
                            </FileDetailUnavailableHeader>
                          </SplitHeaderScope.Pane>
                        </Match>
                        <Match when={true}>
                          <ViewBreadcrumbs.Root
                            value="file"
                            onChange={() => {}}
                          >
                            <nav
                              aria-label="File location"
                              class="flex h-12 items-center px-3"
                            >
                              <ViewBreadcrumbs.Outlet />
                            </nav>
                            <FileDetailUnavailableHeader
                              value={() =>
                                host === 'home' ? (
                                  <HomeUnavailableBreadcrumb
                                    target={target}
                                    value={() => 'file'}
                                  />
                                ) : (
                                  <DriveUnavailableBreadcrumb
                                    entry={{ value: 'file', data: target }}
                                    order={0}
                                    onDelete={() => {}}
                                  />
                                )
                              }
                            >
                              {gate()}
                            </FileDetailUnavailableHeader>
                          </ViewBreadcrumbs.Root>
                        </Match>
                      </Switch>
                    </div>
                    <GlobalBulkEditEntityModal />
                  </SplitPanelContext.Provider>
                </PosthogProvider>
              </AnalyticsContextProvider>
            </MutationUndoProvider>
          </GlobalAppStateProvider>
        </QuickAccessContextProvider>
      </UserContextProvider>
    </QueryClientProvider>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
