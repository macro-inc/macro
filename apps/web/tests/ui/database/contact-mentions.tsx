import '@fontsource-variable/inter';
import '../../../src/index.css';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { QuickAccessContextProvider } from '@core/context/quickAccess/context';
import type {
  Bucket,
  EntityItem,
  ItemForBucket,
  ItemsForBuckets,
  QuickAccessContextValue,
  QuickAccessList,
  QuickAccessListOptions,
} from '@core/context/quickAccess/types';
import { UserContextProvider } from '@core/context/user';
import { staticChannelDirectory } from '@queries/channel/directory';
import { queryClient } from '@queries/client';
import { previewKeys } from '@queries/preview/keys';
import { MemoryRouter, Route } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { okAsync } from 'neverthrow';
import { createSignal } from 'solid-js';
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
import { macroLightTheme } from '../../../src/features/theme/themes/macro-light';
import { themeCssVars } from '../../../src/features/theme/utils/themeCssVars';

const company: EntityItem = {
  kind: 'entity',
  bucket: 'crm_company',
  id: 'company',
  searchText: 'Sample Contact Company',
  sortTimestamp: 0,
  timestamps: {},
  data: {
    type: 'crm_company',
    id: 'company',
    name: 'Sample Contact Company',
    ownerId: 'fixture-team',
    teamId: 'fixture-team',
    hidden: false,
    domains: [],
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
  const companies =
    typeof options === 'object' && options.buckets.includes('crm_company');
  if (companies) Reflect.set(window, 'companySearchEnabled', options.enabled);

  return {
    // Disabled live lists can still hold cached rows and a continuation.
    items: () => (companies ? [company] : []),
    totalCount: () => (companies ? 1 : 0),
    hasMore: () => companies,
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
  { rowId: 'record', cells: { title: 'Sample record' } },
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

const contactId = '10000000-0000-4000-8000-000000000001';
queryClient.setQueryData(previewKeys.item(contactId).queryKey, {
  id: contactId,
  type: 'crm_contact',
  access: 'access',
  loading: false,
  name: 'Sample Contact',
  rawName: 'Sample Contact',
});
for (const [key, token] of Object.entries(themeCssVars(macroLightTheme))) {
  document.documentElement.style.setProperty(key, token);
}
const root = document.getElementById('root');
if (!root) throw new Error('Contact mentions fixture root missing');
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
                  <main class="flex h-dvh flex-col bg-panel text-ink">
                    <DatabaseRecordsView
                      name="Sample database"
                      source={source}
                      view={allRecordsView({
                        id: 'table',
                        database_id: 'database',
                      })}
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

render(
  () => (
    <MemoryRouter>
      <Route path="/" component={Fixture} />
    </MemoryRouter>
  ),
  root
);
