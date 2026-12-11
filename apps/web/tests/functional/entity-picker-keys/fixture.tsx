import '../../../src/index.css';
import { macroLightTheme } from '@app/features/theme/themes/macro-light';
import { themeCssVars } from '@app/features/theme/utils/themeCssVars';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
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
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { EditorPopover } from '@property/editors/popover/EditorPopover';
import { PropertyEntitySelector } from '@property/editors/selectors/PropertyEntitySelector';
import { staticChannelDirectory } from '@queries/channel/directory';
import { queryClient } from '@queries/client';
import { MemoryRouter, Route } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Button } from '@ui';
import { Dropdown } from '@ui/components/Dropdown';
import { createSignal, For, Show, Suspense } from 'solid-js';
import { render } from 'solid-js/web';

for (const [key, token] of Object.entries(themeCssVars(macroLightTheme)))
  document.documentElement.style.setProperty(key, token);
document.documentElement.dataset.themeLight = 'true';
document.documentElement.dataset.touchDevice = String(isTouchDevice());

const TEAM_ID = 'team-1';
const COMPANIES = [
  { id: 'company-acme-corp', name: 'Acme Corp' },
  { id: 'company-acme-labs', name: 'Acme Labs' },
  { id: 'company-beta-corp', name: 'Beta Corp' },
];

const companyItem = (company: (typeof COMPANIES)[number]): EntityItem => ({
  kind: 'entity',
  bucket: 'crm_company',
  id: company.id,
  searchText: company.name,
  sortTimestamp: 0,
  timestamps: {},
  data: {
    type: 'crm_company',
    id: company.id,
    name: company.name,
    ownerId: TEAM_ID,
    teamId: TEAM_ID,
    hidden: false,
    domains: [],
  },
});

const PARAMS = new URLSearchParams(window.location.search);
// `multi=1` picks several companies; `create=1` offers to create a typed name.
const MULTI = PARAMS.get('multi') === '1';
const CREATE = PARAMS.get('create') === '1';

const [searchTerms, setSearchTerms] = createSignal<string[]>([]);

/** Companies whose name holds what the field holds, as Quick Access answers. */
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
  const items = () => {
    if (!companies) return [];
    const term = (options.searchTerm?.() ?? '').trim().toLowerCase();
    if (term && searchTerms().at(-1) !== term)
      setSearchTerms((terms) => [...terms, term]);
    return COMPANIES.filter((company) =>
      company.name.toLowerCase().includes(term)
    ).map(companyItem);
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

const quickAccess: QuickAccessContextValue = {
  useList,
  usesRecordSelection: () => false,
  usesSearchProjection: () => false,
  isLoading: () => false,
  refresh: () => {},
  getById: () => undefined,
  interactionForUser: () => undefined,
};

function EntityPickerKeysFixture() {
  const [open, setOpen] = createSignal(false);
  const [chosen, setChosen] = createSignal<string[]>([]);
  let trigger: HTMLButtonElement | undefined;
  return (
    <main class="min-h-screen bg-panel p-4 text-ink">
      <Button ref={trigger} variant="secondary" onClick={() => setOpen(true)}>
        Company
      </Button>
      <Dropdown
        open={open()}
        onOpenChange={setOpen}
        getAnchorRect={() => trigger?.getBoundingClientRect()}
        placement="bottom-start"
      >
        <Show when={open()}>
          <EditorPopover onClose={() => setOpen(false)}>
            <PropertyEntitySelector
              config={{
                specificEntityType: 'COMPANY',
                isMultiSelect: MULTI,
                placeholder: 'Search companies',
                creation: CREATE
                  ? {
                      namedLabel: (name) => `Create ${name}`,
                      label: () => 'New company',
                      createNamed: async () => undefined,
                      openComposer: () => {},
                    }
                  : undefined,
              }}
              selectedOptions={() => new Set(chosen())}
              setSelectedOptions={(ids) => {
                setChosen([...ids]);
                if (!MULTI) setOpen(false);
              }}
              onCancel={() => setOpen(false)}
            />
          </EditorPopover>
        </Show>
      </Dropdown>
      <output data-testid="chosen" class="mt-4 block font-mono text-xs">
        {chosen().join(' ')}
      </output>
      <ul data-testid="search-terms" class="font-mono text-xs">
        <For each={searchTerms()}>{(term) => <li>{term}</li>}</For>
      </ul>
    </main>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');
render(
  () => (
    <MemoryRouter>
      <Route
        path="/"
        component={() => (
          <AnalyticsContextProvider>
            <PosthogProvider>
              <QueryClientProvider client={queryClient}>
                <UserContextProvider>
                  <Suspense fallback={null}>
                    <EmailLinksContextProvider>
                      <ChannelDirectoryProvider
                        directory={staticChannelDirectory(() => [])}
                      >
                        <QuickAccessContextProvider value={quickAccess}>
                          <EntityPickerKeysFixture />
                        </QuickAccessContextProvider>
                      </ChannelDirectoryProvider>
                    </EmailLinksContextProvider>
                  </Suspense>
                </UserContextProvider>
              </QueryClientProvider>
            </PosthogProvider>
          </AnalyticsContextProvider>
        )}
      />
    </MemoryRouter>
  ),
  root
);
