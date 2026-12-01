import '@app/index.css';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { mountGlobalFocusListener } from '@app/signal/focus';
import { InlinePropertyValue } from '@block-md/component/InlinePropertyValue';
import { ChannelDirectoryProvider } from '@core/context/channels';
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
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Property } from '@property';
import { SYSTEM_PROPERTY_IDS } from '@property/constants';
import { PropertiesProvider } from '@property/context/PropertiesContext';
import type { EntityProperty, PropertyApiValues } from '@property/types';
import { staticChannelDirectory } from '@queries/channel/directory';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { EntityComposer, ImperativeDialogHost } from '@ui';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { creates, listLater, projects } from './store';

const VIEWER = 'macro|viewer@example.com';

const PROJECT: EntityProperty = {
  propertyId: 'pending:project',
  propertyDefinitionId: SYSTEM_PROPERTY_IDS.PROJECT,
  displayName: 'Project',
  isMultiSelect: false,
  specificEntityType: 'INITIATIVE',
  owner: { scope: 'system' },
  createdAt: new Date(0),
  updatedAt: new Date(0),
  valueType: 'ENTITY',
  value: [],
};

/** Quick Access lists the in-memory projects, matching the typed search. */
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
function useList(
  ...args: (Bucket | QuickAccessListOptions)[]
): QuickAccessList {
  const options = typeof args[0] === 'object' ? args[0] : undefined;
  const items = (): QuickAccessItem[] => {
    if (!options?.buckets.includes('initiative')) return [];
    const term = options.searchTerm?.().trim().toLowerCase() ?? '';
    return projects()
      .filter((project) => project.name.toLowerCase().includes(term))
      .map((project, index) => ({
        kind: 'entity',
        id: project.id,
        bucket: 'initiative',
        searchText: project.name,
        sortTimestamp: -index,
        timestamps: {},
        data: {
          type: 'initiative',
          id: project.id,
          name: project.name,
          ownerId: VIEWER,
        },
      }));
  };
  return {
    items,
    totalCount: () => items().length,
    hasMore: () => false,
    isLoading: () => false,
    isLoadingMore: () => false,
    error: () => undefined,
    loadMore: async () => {},
  };
}

const QUICK_ACCESS: QuickAccessContextValue = {
  useList,
  usesRecordSelection: () => false,
  usesSearchProjection: () => true,
  isLoading: () => false,
  refresh: () => {},
  getById: () => undefined,
  interactionForUser: () => undefined,
};

function Fixture() {
  mountGlobalFocusListener();
  const [property, setProperty] = createSignal<EntityProperty>(PROJECT);
  const save = async (_: unknown, value: PropertyApiValues) => {
    if (value.valueType !== 'ENTITY') return;
    setProperty({ ...property(), value: value.refs ?? [] });
  };
  const chosen = () =>
    property()
      .value?.map((reference) => reference.entity_id)
      .join(',') ?? '';

  return (
    <QueryClientProvider client={queryClient}>
      <AnalyticsContextProvider>
        <PosthogProvider>
          <UserContextProvider>
            <ChannelDirectoryProvider
              directory={staticChannelDirectory(() => [])}
            >
              <QuickAccessContextProvider value={QUICK_ACCESS}>
                <main class="flex min-h-dvh items-start justify-center bg-page p-4 pt-16 text-ink">
                  <div class="menu-surface w-full max-w-xl rounded-xl">
                    <EntityComposer.Root>
                      <EntityComposer.Main class="min-h-28 justify-between">
                        <EntityComposer.Title>
                          <p class="text-xl/7 font-medium">
                            Write the launch announcement
                          </p>
                        </EntityComposer.Title>
                        <PropertiesProvider
                          entityType="TASK"
                          canEdit
                          properties={() => [property()]}
                          onRefresh={() => {}}
                          onPropertyAdded={() => {}}
                          onPropertyDeleted={() => {}}
                          saveHandler={{
                            saveProperty: save,
                            saveDate: async () => {},
                          }}
                        >
                          <EntityComposer.Properties>
                            <InlinePropertyValue
                              property={property()}
                              emptyLabel="Project"
                              editor={
                                isTouchDevice()
                                  ? Property.SheetEditor
                                  : Property.PopoverEditor
                              }
                            />
                          </EntityComposer.Properties>
                        </PropertiesProvider>
                      </EntityComposer.Main>
                    </EntityComposer.Root>
                  </div>
                </main>
                <output hidden data-testid="project">
                  {chosen()}
                </output>
                <output hidden data-testid="creates">
                  {creates().join('|')}
                </output>
                <ImperativeDialogHost />
              </QuickAccessContextProvider>
            </ChannelDirectoryProvider>
          </UserContextProvider>
        </PosthogProvider>
      </AnalyticsContextProvider>
    </QueryClientProvider>
  );
}

declare global {
  interface Window {
    /** Lists a project as a later page would, for the spec to call. */
    listLaterProject: (name: string) => void;
  }
}
window.listLaterProject = listLater;

document.documentElement.dataset.touchDevice = String(isTouchDevice());
applyTheme('Macro Light');
const root = document.getElementById('root');
if (!root) throw new Error('Fixture root missing');
render(() => <Fixture />, root);
