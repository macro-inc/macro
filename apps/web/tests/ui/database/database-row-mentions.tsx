import '@fontsource-variable/inter';
import '../../../src/index.css';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { setGlobalSplitManager } from '@app/signal/splitLayout';
import type { SplitManager } from '@components/app/split-layout/layoutManager';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { QuickAccessContextProvider } from '@core/context/quickAccess/context';
import type {
  Bucket,
  ItemForBucket,
  ItemsForBuckets,
  QuickAccessContextValue,
  QuickAccessList,
  QuickAccessListOptions,
  UserItem,
} from '@core/context/quickAccess/types';
import { UserContextProvider } from '@core/context/user';
import { Property as PropertyNS } from '@property';
import { EntityLinkPill } from '@property/component/EntityLinkPill';
import { PropertiesProvider } from '@property/context/PropertiesContext';
import type { Property } from '@property/types';
import { authKeys } from '@queries/auth/keys';
import { staticChannelDirectory } from '@queries/channel/directory';
import { queryClient } from '@queries/client';
import type { EntityType } from '@service-properties/generated/schemas/entityType';
import { MemoryRouter, Route } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { okAsync } from 'neverthrow';
import { createMemo, createSignal, For, Show } from 'solid-js';
import { render } from 'solid-js/web';
import {
  DatabaseMentionPicker,
  DatabaseTextEditor,
  DatabaseTextValue,
} from '../../../src/features/block-database/database-mentions';
import type { DatabaseRowsSource } from '../../../src/features/database/context/table-source';
import type { DatabaseViewColumn } from '../../../src/features/database/core/database-view';
import {
  type DatabaseRow,
  type DatabaseRowMutation,
  optimisticRows,
} from '../../../src/features/database/core/table';
import { allRecordsView } from '../../../src/features/database/core/views';
import { DatabaseRecordsView } from '../../../src/features/database/views/database-records-view';
import { PropertyEntitySelector } from '../../../src/features/property/editors/selectors/PropertyEntitySelector';
import { getPropertyDataTypeDropdownOptions } from '../../../src/features/property/utils/display';
import { PropertyDataTypeIcon } from '../../../src/features/property/utils/PropertyDataTypeIcon';
import { macroDarkTheme } from '../../../src/features/theme/themes/macro-dark';
import { macroLightTheme } from '../../../src/features/theme/themes/macro-light';
import { themeCssVars } from '../../../src/features/theme/utils/themeCssVars';

const params = new URLSearchParams(window.location.search);
const isDark = params.get('theme') === 'dark';
const activeTheme = isDark ? macroDarkTheme : macroLightTheme;

document.documentElement.classList.toggle('dark', isDark);
document.documentElement.style.colorScheme = isDark ? 'dark' : 'light';
document.documentElement.dataset.theme = isDark ? 'dark' : 'light';
for (const [key, token] of Object.entries(themeCssVars(activeTheme))) {
  document.documentElement.style.setProperty(key, token);
}

const openedSplits: { content: unknown; options: unknown }[] = [];
Reflect.set(window, 'openedSplits', openedSplits);
const fixtureSplitManager: Partial<SplitManager> = {
  openWithSplit(content, options) {
    openedSplits.push({ content, options });
    return { status: 'navigating' };
  },
};
setGlobalSplitManager(fixtureSplitManager as SplitManager);

queryClient.setQueryData(authKeys.userInfo.queryKey, {
  authenticated: true,
  id: 'macro|fixture@example.invalid',
  email: 'fixture@example.invalid',
  name: 'Fixture User',
  permissions: [],
});

const sampleTeammate: UserItem = {
  kind: 'user',
  bucket: 'person',
  id: 'macro|teammate@example.invalid',
  searchText: 'Sample Teammate | teammate@example.invalid',
  sortTimestamp: 0,
  timestamps: {},
  data: {
    id: 'macro|teammate@example.invalid',
    email: 'teammate@example.invalid',
    name: 'Sample Teammate',
  },
};

function useList(): QuickAccessList;
function useList<B extends Bucket>(
  ...buckets: [B]
): QuickAccessList<ItemForBucket<B>>;
function useList<B extends Bucket[]>(
  ...buckets: B
): QuickAccessList<ItemsForBuckets<B>>;
function useList<const B extends readonly Bucket[]>(
  options: QuickAccessListOptions<B>
): QuickAccessList<ItemForBucket<B[number]>>;
function useList(
  ...args: Bucket[] | [QuickAccessListOptions]
): QuickAccessList {
  const options = args[0];
  const isPerson =
    typeof options === 'object'
      ? options.buckets.includes('person')
      : args.some((arg) => arg === 'person');
  return {
    items: () => (isPerson ? [sampleTeammate] : []),
    totalCount: () => (isPerson ? 1 : 0),
    hasMore: () => false,
    isLoading: () => false,
    isLoadingMore: () => false,
    error: () => undefined,
    loadMore: async () => {},
  };
}

const quickAccess: QuickAccessContextValue = {
  useList,
  usesRecordSelection: () => false,
  usesSearchProjection: () => true,
  isLoading: () => false,
  refresh: () => {},
  getById: () => undefined,
  interactionForUser: () => undefined,
};

const columns: DatabaseViewColumn[] = [
  {
    id: 'title',
    name: 'Name',
    dataType: 'STRING',
    isMultiSelect: false,
    options: [],
    writable: false,
  },
  {
    id: 'notes',
    name: 'Notes',
    dataType: 'STRING',
    isMultiSelect: false,
    options: [],
    writable: true,
    inferType: true,
  },
];

const [rows, setRows] = createSignal<DatabaseRow[]>([
  { rowId: 'record', cells: { title: 'Release brief' } },
]);
const [version, setVersion] = createSignal(1);
const writes: DatabaseRowMutation[] = [];
Reflect.set(window, 'databaseWrites', writes);

const source: DatabaseRowsSource = {
  columns: () => columns,
  snapshot: () => ({ rows: rows(), retained: rows(), version: version() }),
  loading: () => false,
  refreshing: () => false,
  error: () => undefined,
  retain: () => {},
  refresh: () => okAsync(undefined),
  write: (mutation) => {
    writes.push(mutation);
    setRows((current) => optimisticRows(current, [mutation]));
    setVersion((current) => current + 1);
    return okAsync({ version: version(), insertedRowIds: [] });
  },
  addOption: () => okAsync(undefined),
};

const [selectedRowIds, setSelectedRowIds] = createSignal<Set<string>>(
  new Set()
);
const [selectedRowInfo, setSelectedRowInfo] = createSignal<
  { id: string; entity_type: EntityType; name: string }[]
>([]);
Reflect.set(window, 'selectedDatabaseRows', []);

const linkedMilestoneProperty = createMemo<
  Extract<Property, { valueType: 'ENTITY' }>
>(() => ({
  propertyId: 'prop-linked-milestone',
  propertyDefinitionId: 'def-linked-milestone',
  displayName: 'Linked milestone',
  isMultiSelect: true,
  owner: { scope: 'system' },
  specificEntityType: 'DATABASE_ROW',
  createdAt: '2026-01-01T00:00:00Z',
  updatedAt: '2026-01-01T00:00:00Z',
  valueType: 'ENTITY',
  value: [...selectedRowIds()].map((entityId) => ({
    entity_id: entityId,
    entity_type: 'DATABASE_ROW' as const,
  })),
}));

const propertyTypeOptions = getPropertyDataTypeDropdownOptions();
const propertyTypeOption = propertyTypeOptions.find(
  (option) => option.value === 'entity:DATABASE_ROW'
);

const recordsView = {
  ...allRecordsView({
    id: 'table',
    database_id: 'database',
  }),
  layout: {
    kind: 'table' as const,
    columns: [
      { column: 'title', width: 140 },
      { column: 'notes', width: 380 },
    ],
  },
};

function Fixture() {
  return (
    <AnalyticsContextProvider>
      <PosthogProvider>
        <QueryClientProvider client={queryClient}>
          <UserContextProvider>
            <ChannelDirectoryProvider
              directory={staticChannelDirectory(() => [])}
            >
              <QuickAccessContextProvider value={quickAccess}>
                <StaticMarkdownContext>
                  <main class="min-h-dvh bg-surface-0 text-ink p-6">
                    <div class="mx-auto grid max-w-6xl grid-cols-1 gap-6 md:grid-cols-2">
                      <section
                        data-testid="properties-panel-card"
                        class="flex flex-col gap-3 rounded-xl border border-edge bg-panel p-4 shadow-sm"
                      >
                        <div class="flex items-center justify-between border-b border-edge-divider pb-2.5">
                          <div class="flex items-center gap-2">
                            <PropertyDataTypeIcon
                              property={{
                                valueType: 'ENTITY',
                                specificEntityType: 'DATABASE_ROW',
                              }}
                              class="size-4 text-ink-muted"
                            />
                            <h2 class="text-sm font-semibold text-ink">
                              Properties Panel · Linked milestone
                            </h2>
                          </div>
                          <span
                            data-testid="property-type-badge"
                            class="inline-flex items-center gap-1.5 rounded-md bg-hover px-2 py-0.5 text-xs font-medium text-ink-muted"
                          >
                            {propertyTypeOption?.label ?? 'Missing'}
                          </span>
                        </div>

                        <PropertiesProvider
                          entityId="doc-fixture-1"
                          entityType="DOCUMENT"
                          canEdit
                          properties={() => [linkedMilestoneProperty()]}
                          onRefresh={() => {}}
                          onPropertyAdded={() => {}}
                          onPropertyDeleted={() => {}}
                          saveHandler={{
                            saveProperty: async () => {},
                            saveDate: async () => {},
                          }}
                        >
                          <div
                            data-testid="selected-row-chips"
                            class="flex min-h-9 flex-wrap items-center gap-1.5 rounded-lg border border-edge-divider bg-surface-1 px-2.5 py-1.5"
                          >
                            <Show
                              when={selectedRowInfo().length > 0}
                              fallback={
                                <span class="text-xs text-ink-muted">
                                  No database rows linked yet
                                </span>
                              }
                            >
                              <For each={selectedRowInfo()}>
                                {(item) => {
                                  const itemProperty = (): Property => ({
                                    ...linkedMilestoneProperty(),
                                    isMultiSelect: false,
                                    value: [
                                      {
                                        entity_id: item.id,
                                        entity_type: 'DATABASE_ROW',
                                      },
                                    ],
                                  });
                                  return (
                                    <div data-testid="selected-row-chip">
                                      <PropertyNS.Root
                                        property={itemProperty()}
                                        canEdit
                                        onSave={async () => {}}
                                      >
                                        <EntityLinkPill
                                          property={itemProperty()}
                                          fallback={<span>{item.name}</span>}
                                          openLabel={(name) => `Open ${name}`}
                                          changeLabel="Change linked milestone"
                                        />
                                      </PropertyNS.Root>
                                    </div>
                                  );
                                }}
                              </For>
                            </Show>
                          </div>
                        </PropertiesProvider>

                        <div class="rounded-lg border border-edge bg-panel p-2">
                          <PropertyEntitySelector
                            config={{
                              isMultiSelect: true,
                              placeholder: 'Search database rows...',
                              specificEntityType: 'DATABASE_ROW',
                              visibleCheckboxes: true,
                            }}
                            selectedOptions={selectedRowIds}
                            setSelectedOptions={(next, entityInfo) => {
                              const nextInfo = entityInfo ?? [];
                              setSelectedRowIds(new Set(next));
                              setSelectedRowInfo(nextInfo);
                              Reflect.set(
                                window,
                                'selectedDatabaseRows',
                                nextInfo
                              );
                            }}
                            autoFocus={false}
                          />
                        </div>
                      </section>

                      <section
                        data-testid="mentions-card"
                        class="flex flex-col gap-3 rounded-xl border border-edge bg-panel p-4 shadow-sm"
                      >
                        <div class="flex items-center justify-between border-b border-edge-divider pb-2.5">
                          <h2 class="text-sm font-semibold text-ink">
                            @ Mentions Menu · Database rows
                          </h2>
                          <span class="text-xs text-ink-muted">
                            Click Notes cell &amp; type @
                          </span>
                        </div>
                        <div class="min-h-72 flex-1 rounded-lg border border-edge-divider bg-surface-1">
                          <DatabaseRecordsView
                            name="Project notes"
                            source={source}
                            view={recordsView}
                            canEdit
                            stored={false}
                            renderTextEditor={(props) => (
                              <DatabaseTextEditor {...props} />
                            )}
                            renderTextValue={(value) => (
                              <DatabaseTextValue value={value} />
                            )}
                            renderMentionPicker={(props) => (
                              <DatabaseMentionPicker {...props} />
                            )}
                          />
                        </div>
                      </section>
                    </div>
                  </main>
                </StaticMarkdownContext>
              </QuickAccessContextProvider>
            </ChannelDirectoryProvider>
          </UserContextProvider>
        </QueryClientProvider>
      </PosthogProvider>
    </AnalyticsContextProvider>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Database row mentions fixture root missing');

render(
  () => (
    <MemoryRouter>
      <Route path="/" component={Fixture} />
    </MemoryRouter>
  ),
  root
);
