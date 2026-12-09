import '@fontsource-variable/inter';
import '../../../src/index.css';
import {
  databaseDetailSearch,
  databaseDetailSearchCodec,
} from '@app/features/block-database/database-route';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { setGlobalSplitManager } from '@app/signal/splitLayout';
import type { SplitManager } from '@components/app/split-layout/layoutManager';
import { DocumentMention } from '@core/component/LexicalMarkdown/component/decorator/DocumentMention';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { UserContextProvider } from '@core/context/user';
import { buildSimpleEntityUrl } from '@core/util/url';
import { Property as PropertyNS } from '@property';
import { EntityLinkPill } from '@property/component/EntityLinkPill';
import { PropertiesProvider } from '@property/context/PropertiesContext';
import { EntityCollectionProperty } from '@property/side-panel/properties/EntityCollectionProperty';
import type { Property } from '@property/types';
import { staticChannelDirectory } from '@queries/channel/directory';
import { queryClient } from '@queries/client';
import { MemoryRouter, Route } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Layer } from '@ui';
import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { DatabaseMentionValue } from '../../../src/features/block-database/database-mentions';
import { RecordPanel } from '../../../src/features/database/components/record-panel';
import type { DatabaseViewColumn } from '../../../src/features/database/core/database-view';
import type { DatabaseRow } from '../../../src/features/database/core/table';
import { macroDarkTheme } from '../../../src/features/theme/themes/macro-dark';
import { macroLightTheme } from '../../../src/features/theme/themes/macro-light';
import { themeCssVars } from '../../../src/features/theme/utils/themeCssVars';

const DATABASE_ID = 'db000000-0000-4000-8000-000000000001';
const TABLE_ID = '7ab00000-0000-4000-8000-000000000001';
const ROW_RENEWAL_ID = '70000000-0000-4000-8000-000000000001';
const ROW_MIGRATION_ID = '70000000-0000-4000-8000-000000000002';
const ROW_UNTITLED_ID = '70000000-0000-4000-8000-000000000003';
const ROW_DENIED_ID = '70000000-0000-4000-8000-000000000004';

const params = new URLSearchParams(window.location.search);
const isDark = params.get('theme') === 'dark';
const activeTheme = isDark ? macroDarkTheme : macroLightTheme;
document.documentElement.classList.toggle('dark', isDark);
document.documentElement.style.colorScheme = isDark ? 'dark' : 'light';
for (const [key, token] of Object.entries(themeCssVars(activeTheme))) {
  document.documentElement.style.setProperty(key, token);
}

type OpenedSplitRecord = {
  content: unknown;
  options: unknown;
};

const openedSplits: OpenedSplitRecord[] = [];
const copiedLinks: string[] = [];
const shareClicks: number[] = [];
Reflect.set(window, 'openedSplits', openedSplits);
Reflect.set(window, 'copiedLinks', copiedLinks);
Reflect.set(window, 'shareClicks', shareClicks);

const [openRowId, setOpenRowId] = createSignal<string | null>(null);
const [copiedToast, setCopiedToast] = createSignal(false);

const fixtureSplitManager: Partial<SplitManager> = {
  openWithSplit(content, options) {
    openedSplits.push({ content, options });
    const rawDetail = options?.search?.[databaseDetailSearch.namespace];
    if (
      content.type === 'database' &&
      rawDetail &&
      typeof rawDetail !== 'function'
    ) {
      const decoded = databaseDetailSearchCodec.parse(rawDetail);
      if (decoded.value.rowId) setOpenRowId(decoded.value.rowId);
    }
    return { status: 'navigating' };
  },
};
setGlobalSplitManager(fixtureSplitManager as SplitManager);

const multiRowProperty: Property = {
  propertyId: 'prop-related-deals',
  propertyDefinitionId: 'def-related-deals',
  displayName: 'Related deals',
  isMultiSelect: true,
  owner: { scope: 'system' },
  specificEntityType: 'DATABASE_ROW',
  createdAt: '2026-01-01T00:00:00Z',
  updatedAt: '2026-01-01T00:00:00Z',
  valueType: 'ENTITY',
  value: [
    { entity_id: ROW_RENEWAL_ID, entity_type: 'DATABASE_ROW' },
    { entity_id: ROW_UNTITLED_ID, entity_type: 'DATABASE_ROW' },
    { entity_id: ROW_DENIED_ID, entity_type: 'DATABASE_ROW' },
  ],
};

const singleRowProperty: Property = {
  propertyId: 'prop-primary-deal',
  propertyDefinitionId: 'def-primary-deal',
  displayName: 'Primary record',
  isMultiSelect: false,
  owner: { scope: 'system' },
  specificEntityType: 'DATABASE_ROW',
  createdAt: '2026-01-01T00:00:00Z',
  updatedAt: '2026-01-01T00:00:00Z',
  valueType: 'ENTITY',
  value: [{ entity_id: ROW_MIGRATION_ID, entity_type: 'DATABASE_ROW' }],
};

const recordColumns: DatabaseViewColumn[] = [
  {
    id: 'name',
    name: 'Deal name',
    dataType: 'STRING',
    isMultiSelect: false,
    options: [],
    writable: true,
  },
  {
    id: 'stage',
    name: 'Stage',
    dataType: 'STRING',
    isMultiSelect: false,
    options: [],
    writable: true,
  },
  {
    id: 'arr',
    name: 'Annual value',
    dataType: 'STRING',
    isMultiSelect: false,
    options: [],
    writable: true,
  },
  {
    id: 'owner',
    name: 'Account owner',
    dataType: 'STRING',
    isMultiSelect: false,
    options: [],
    writable: true,
  },
];

const recordById: Record<string, DatabaseRow> = {
  [ROW_RENEWAL_ID]: {
    rowId: ROW_RENEWAL_ID,
    cells: {
      name: 'Enterprise Renewal',
      stage: 'Negotiation',
      arr: '$185,000',
      owner: 'Operations',
    },
  },
  [ROW_MIGRATION_ID]: {
    rowId: ROW_MIGRATION_ID,
    cells: {
      name: 'Q4 Platform Migration',
      stage: 'In progress',
      arr: '$92,000',
      owner: 'Engineering',
    },
  },
  [ROW_UNTITLED_ID]: {
    rowId: ROW_UNTITLED_ID,
    cells: {
      name: null,
      stage: 'Draft',
      arr: '$0',
      owner: 'Finance',
    },
  },
};

function Fixture() {
  const saving = createSignal(false);
  const currentRow = () => {
    const id = openRowId();
    return id ? recordById[id] : undefined;
  };
  const copyRowLink = (rowId: string) => {
    const url = buildSimpleEntityUrl(
      { type: 'database', id: DATABASE_ID },
      { tableId: TABLE_ID, rowId }
    );
    copiedLinks.push(url);
    setCopiedToast(true);
  };

  return (
    <AnalyticsContextProvider>
      <PosthogProvider>
        <QueryClientProvider client={queryClient}>
          <UserContextProvider>
            <ChannelDirectoryProvider
              directory={staticChannelDirectory(() => [])}
            >
              <main class="min-h-dvh bg-canvas-base p-8 text-ink">
                <div class="mx-auto grid max-w-4xl gap-6">
                  <header class="flex items-center justify-between border-b border-edge-muted pb-3">
                    <div>
                      <h1 class="text-base font-semibold tracking-tight text-ink">
                        Database Row Entities
                      </h1>
                      <p class="text-xs text-ink-muted">
                        Properties panel chips, database grid cells, inline
                        mentions, and record link sharing
                      </p>
                    </div>
                    <span class="rounded-full border border-edge-muted bg-panel px-2.5 py-0.5 text-[11px] font-medium text-ink-muted">
                      {isDark ? 'Dark mode' : 'Light mode'}
                    </span>
                  </header>

                  <section
                    data-testid="properties-panel-section"
                    class="rounded-xl border border-edge-muted bg-panel p-5"
                  >
                    <h2 class="mb-3 text-xs font-semibold uppercase tracking-wide text-ink-muted">
                      Properties Panel &amp; Grid Cells
                    </h2>
                    <PropertiesProvider
                      entityId="task-0001"
                      entityType="DOCUMENT"
                      canEdit
                      properties={() => [multiRowProperty, singleRowProperty]}
                      onRefresh={() => {}}
                      onPropertyAdded={() => {}}
                      onPropertyDeleted={() => {}}
                      saveHandler={{
                        saveProperty: async () => {},
                        saveDate: async () => {},
                      }}
                    >
                      <div class="flex flex-col gap-4">
                        <EntityCollectionProperty
                          entityId="task-0001"
                          property={multiRowProperty}
                          saving={saving}
                          onRefresh={async () => {}}
                          onSave={async (_prop, _vals, onAccepted) => {
                            onAccepted();
                          }}
                          actionsBeforeAdd={null}
                          actionsAfterAdd={null}
                        />
                        <div class="flex items-center gap-3 border-t border-edge-muted/60 pt-3">
                          <span class="w-28 shrink-0 text-xs text-ink-muted">
                            Primary record
                          </span>
                          <PropertyNS.Root
                            property={singleRowProperty}
                            canEdit
                            onSave={async () => {}}
                          >
                            <EntityLinkPill
                              property={singleRowProperty}
                              fallback={<span>No record</span>}
                              openLabel={(name) => `Open ${name}`}
                              changeLabel="Change primary record"
                            />
                          </PropertyNS.Root>
                        </div>
                        <div class="flex items-center gap-3 border-t border-edge-muted/60 pt-3">
                          <span class="w-28 shrink-0 text-xs text-ink-muted">
                            Grid entity cell
                          </span>
                          <Layer depth={2}>
                            <div
                              data-testid="grid-entity-cell"
                              class="inline-flex h-8 items-center rounded-md border border-edge-muted bg-surface px-2.5 text-[13px] text-ink"
                            >
                              <DatabaseMentionValue
                                id={ROW_RENEWAL_ID}
                                entityType="DATABASE_ROW"
                              />
                            </div>
                          </Layer>
                        </div>
                      </div>
                    </PropertiesProvider>
                  </section>

                  <section
                    data-testid="inline-mentions-section"
                    class="rounded-xl border border-edge-muted bg-panel p-5"
                  >
                    <h2 class="mb-3 text-xs font-semibold uppercase tracking-wide text-ink-muted">
                      Inline Mention Chips &amp; Agent Chat
                    </h2>
                    <div class="flex flex-col gap-3 text-sm leading-6 text-ink">
                      <p data-testid="direct-row-mention-line">
                        Reviewed renewal scope on{' '}
                        <DocumentMention
                          key="mention-direct"
                          documentId={ROW_RENEWAL_ID}
                          documentName=""
                          blockName="database_row"
                          blockParams={{}}
                          theme={{}}
                        />{' '}
                        and confirmed pricing terms before kickoff.
                      </p>
                      <p data-testid="pasted-url-mention-line">
                        Pasted row link from CRM:{' '}
                        <DocumentMention
                          key="mention-pasted"
                          documentId={DATABASE_ID}
                          documentName=""
                          blockName="database"
                          blockParams={{
                            tableId: TABLE_ID,
                            rowId: ROW_MIGRATION_ID,
                          }}
                          theme={{}}
                        />{' '}
                        is tracked for Friday sign-off.
                      </p>
                      <p data-testid="denied-row-mention-line">
                        Restricted row reference:{' '}
                        <DocumentMention
                          key="mention-denied"
                          documentId={ROW_DENIED_ID}
                          documentName=""
                          blockName="database_row"
                          blockParams={{}}
                          theme={{}}
                        />{' '}
                        stays redacted for viewers without access.
                      </p>
                    </div>
                  </section>
                </div>

                <Show when={copiedToast()}>
                  <div
                    role="status"
                    data-testid="copy-toast"
                    class="fixed right-6 bottom-6 z-50 rounded-lg border border-edge-muted bg-panel px-3 py-2 text-xs font-medium text-ink shadow-md"
                  >
                    Link copied
                  </div>
                </Show>

                <Show when={currentRow()}>
                  {(row) => (
                    <RecordPanel
                      row={row()}
                      tableName="Deals"
                      columns={recordColumns}
                      canEdit
                      pending={false}
                      onRetry={() => {}}
                      position={0}
                      total={3}
                      renderCell={(current, column) => (
                        <div class="px-2.5 py-2 text-sm text-ink">
                          {String(current().cells[column().id] ?? 'Untitled')}
                        </div>
                      )}
                      onClose={() => setOpenRowId(null)}
                      onNavigate={() => {}}
                      onRequestDelete={() => {}}
                      onCopyLink={() => copyRowLink(row().rowId)}
                      onShare={() => shareClicks.push(Date.now())}
                    />
                  )}
                </Show>
              </main>
            </ChannelDirectoryProvider>
          </UserContextProvider>
        </QueryClientProvider>
      </PosthogProvider>
    </AnalyticsContextProvider>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Row entity chips fixture root missing');

render(
  () => (
    <MemoryRouter>
      <Route path="*" component={Fixture} />
    </MemoryRouter>
  ),
  root
);
