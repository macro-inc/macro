import '../../../src/index.css';
import { PipelineMentionPicker } from '@app/features/crm/pipeline-mention-picker';
import { GridCell } from '@app/features/database/components/grid-cell';
import type { DatabaseViewColumn } from '@app/features/database/core/database-view';
import { macroLightTheme } from '@app/features/theme/themes/macro-light';
import { themeCssVars } from '@app/features/theme/utils/themeCssVars';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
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
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { IUser } from '@core/user';
import { authKeys } from '@queries/auth/keys';
import { staticChannelDirectory } from '@queries/channel/directory';
import { queryClient } from '@queries/client';
import { MemoryRouter, Route } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createSignal, Suspense } from 'solid-js';
import { render } from 'solid-js/web';

for (const [key, token] of Object.entries(themeCssVars(macroLightTheme)))
  document.documentElement.style.setProperty(key, token);
document.documentElement.dataset.themeLight = 'true';
document.documentElement.dataset.touchDevice = String(isTouchDevice());

const VIEWER: IUser = {
  id: 'macro|morgan@example.com',
  email: 'morgan@example.com',
  name: 'Morgan Reyes',
};

const TEAMMATES: IUser[] = [
  {
    id: 'macro|seamus@example.com',
    email: 'seamus@example.com',
    name: 'Seamus Edson',
  },
  {
    id: 'macro|sean@example.com',
    email: 'sean@example.com',
    name: 'Sean Aye',
  },
  {
    id: 'macro|ava@example.com',
    email: 'ava@example.com',
    name: 'Ava Chen',
  },
  {
    id: 'macro|liam@example.com',
    email: 'liam@example.com',
    name: 'Liam Patel',
  },
];

const ALL_PEOPLE: Record<string, IUser> = Object.fromEntries(
  [VIEWER, ...TEAMMATES].map((user) => [user.id, user])
);

queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: VIEWER.id,
  userId: VIEWER.id,
  email: VIEWER.email,
  // The legacy identity name is often empty; the picker names the viewer from
  // their own name (/user/name), as the sidebar does.
  name: '',
  authenticated: true,
  permissions: [],
  licenseStatus: 'active',
  tutorialComplete: true,
  isAgent: false,
  hasChromeExt: false,
  hasTrialed: false,
  aiDataConsent: false,
  referralCode: '',
});

function toUserItem(user: IUser, personOrder: number): UserItem {
  return {
    id: user.id,
    data: user,
    kind: 'user',
    bucket: 'person',
    personOrder,
    sortTimestamp: 0,
    timestamps: {},
    searchText: `${user.name} | ${user.email}`,
  };
}

/**
 * Mirrors the real PeopleMode::Mention directory window: browsing lists
 * teammates first without the viewer; typing searches all directory contacts
 * including the viewer.
 */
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
  const first = args[0];
  const options: QuickAccessListOptions | undefined =
    typeof first === 'object' ? first : undefined;
  const isPerson =
    !options ||
    options.buckets.length === 0 ||
    options.buckets.includes('person');
  const items = (): UserItem[] => {
    if (!isPerson || options?.enabled?.() === false) return [];
    const term = (options?.searchTerm?.() ?? '').trim().toLowerCase();
    if (!term) return TEAMMATES.map((user, index) => toUserItem(user, index));
    return [...TEAMMATES, VIEWER]
      .filter((user) =>
        `${user.name} ${user.email}`.toLowerCase().includes(term)
      )
      .map((user, index) => toUserItem(user, index));
  };
  const list: QuickAccessList<UserItem> = {
    error: () => undefined,
    items,
    windowKey: () => (items().length ? 'fixture-window' : undefined),
    totalCount: () => items().length,
    hasMore: () => false,
    isLoading: () => false,
    isLoadingMore: () => false,
    loadMore: async () => {},
  };
  return list as QuickAccessList;
}

const directoryQuickAccess: QuickAccessContextValue = {
  useList,
  usesRecordSelection: () => false,
  usesSearchProjection: () => false,
  isLoading: () => false,
  refresh: () => {},
  getById: () => undefined,
  interactionForUser: () => undefined,
};

const ownerColumn: DatabaseViewColumn = {
  id: 'owner',
  name: 'Owner',
  dataType: 'ENTITY',
  specificEntityType: 'USER',
  writable: true,
  isMultiSelect: false,
  options: [],
};

function PipelineAssigneePickerFixture() {
  const [owner, setOwner] = createSignal<string | null>(null);

  return (
    <AnalyticsContextProvider>
      <PosthogProvider>
        <QueryClientProvider client={queryClient}>
          <UserContextProvider>
            <Suspense fallback={null}>
              <EmailLinksContextProvider>
                <ChannelDirectoryProvider
                  directory={staticChannelDirectory(() => [])}
                >
                  <QuickAccessContextProvider value={directoryQuickAccess}>
                    <StaticMarkdownContext>
                      <main class="min-h-screen bg-panel p-4 text-ink">
                        <section
                          aria-label="Pipeline row"
                          class="w-full max-w-md rounded-xl border border-edge-muted bg-canvas-base"
                        >
                          <div class="grid grid-cols-[8rem_minmax(0,1fr)] items-center border-b border-edge-muted px-3 py-2 text-xs font-medium text-ink-muted">
                            <span>Deal</span>
                            <span>Owner</span>
                          </div>
                          <div class="grid grid-cols-[8rem_minmax(0,1fr)] items-center px-1 py-1 text-sm">
                            <span class="truncate px-2 font-medium">
                              Northwind
                            </span>
                            <GridCell
                              column={ownerColumn}
                              value={owner()}
                              canEdit
                              emptyLabel="Unassigned"
                              renderMentionPicker={(picker) => (
                                <PipelineMentionPicker {...picker} />
                              )}
                              renderMentionValue={(id) => (
                                <span data-testid="selected-owner-label">
                                  {ALL_PEOPLE[id]?.name ?? id}
                                </span>
                              )}
                              onMention={async (mention) => {
                                setOwner(mention.id);
                                return true;
                              }}
                              onWrite={async (value) => {
                                setOwner(
                                  typeof value === 'string' ? value : null
                                );
                                return true;
                              }}
                              onAddOption={async () => false}
                            />
                          </div>
                        </section>
                        <output
                          data-testid="selected-owner-id"
                          class="mt-4 block font-mono text-xs text-ink-muted"
                        >
                          {owner() ?? ''}
                        </output>
                      </main>
                    </StaticMarkdownContext>
                  </QuickAccessContextProvider>
                </ChannelDirectoryProvider>
              </EmailLinksContextProvider>
            </Suspense>
          </UserContextProvider>
        </QueryClientProvider>
      </PosthogProvider>
    </AnalyticsContextProvider>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');
render(
  () => (
    <MemoryRouter>
      <Route path="/" component={PipelineAssigneePickerFixture} />
    </MemoryRouter>
  ),
  root
);
