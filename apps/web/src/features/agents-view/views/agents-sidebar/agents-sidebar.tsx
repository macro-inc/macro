import {
  createListController,
  useListInteractions,
} from '@app/components/list';
import {
  CollapsibleSection,
  useViewControlHotkeys,
  ViewSidebar,
} from '@app/components/view-shell';
import { toEntityActionListState } from '@app/features/next-soup/actions';
import { MaybeSoupEntityActionDrawerManager } from '@app/features/soup';
import { withEntityNotifications } from '@app/features/soup/entity-notifications';
import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { fireAndForget } from '@core/util/fireAndForget';
import { unreadFilterFn } from '@entity/utils/filter';
import { useFavoritesData } from '@queries/favorites/favorites';
import { Key } from '@solid-primitives/keyed';
import { Button, cn } from '@ui';
import { createMemo, createSignal, createUniqueId, Show } from 'solid-js';
import { AgentCreateMenu } from '../../components/AgentsSidebar';
import { AgentsSidebarFooter } from '../../components/agents-sidebar/footer';
import { AgentsSidebarHeader } from '../../components/agents-sidebar/header';
import { AgentsSidebarRoot } from '../../components/agents-sidebar/root';
import {
  ConversationFiltersControl,
  type ConversationFiltersProps,
} from '../../components/conversation-filters/conversation-filters';
import { ConversationSectionHeading } from '../../components/conversation-section/heading';
import { ConversationSkeleton } from '../../components/conversation-skeleton/conversation-skeleton';
import { ConversationSortControl } from '../../components/conversation-sort/conversation-sort';
import { SessionStatusGlyph } from '../../components/session-status-glyph/session-status-glyph';
import type { ConversationActions } from '../../context/conversation-actions';
import type { AgentKind } from '../../core/agent-kind';
import {
  activeFilterCount,
  conversationFacts,
  conversationMatchesFilters,
} from '../../core/conversation-filters';
import {
  type ConversationSort,
  favoriteConversationIdentity,
} from '../../core/conversation-list';
import type { AgentsMode } from '../../core/mode';
import type { AgentsPage } from '../../core/pages';
import {
  type AgentConversationEntity,
  conversationMatchesSearch,
  partitionArchived,
} from '../../core/recent-conversations';
import { createConversationList } from '../../primitives/conversation-list';
import { createFavoriteConversationsSource } from '../../queries/favorite-conversations';
import { ConversationContextMenu } from '../shared/conversation-context-menu/conversation-context-menu';
import { ConversationRow } from '../shared/conversation-row/conversation-row';
import { focusConversationRow } from '../shared/conversation-row/focus-conversation-row';

export type DesktopAgentsSidebarProps = ConversationFiltersProps & {
  ownerId?: string;
  sort: ConversationSort;
  onSortChange: (sort: ConversationSort) => void;
  activePage?: AgentsPage;
  onOpenPage: (page: AgentsPage) => void;
  onCreateAgent: (kind: AgentKind) => void;
  onCreateRoutine: () => void;
  modeForConversation: (conversation: AgentConversationEntity) => AgentsMode;
  activeConversationId?: string;
  search: string;
  conversations: AgentConversationEntity[];
  archived: AgentConversationEntity[];
  loading: boolean;
  error: boolean;
  hasNextPage: boolean;
  loadingNextPage: boolean;
  showOpenPullRequests: boolean;
  onSearchChange: (search: string) => void;
  onOpenConversation: (
    conversation: AgentConversationEntity,
    event?: MouseEvent
  ) => void;
  onRetry: () => void;
  onLoadMore: () => void;
  actions: ConversationActions;
};

export function DesktopAgentsSidebar(props: DesktopAgentsSidebarProps) {
  const panel = useSplitPanelOrThrow();
  const [searchOpen, setSearchOpen] = createSignal(false);
  const [conversationsOpen, setConversationsOpen] = createSignal(true);
  const [favoritesOpen, setFavoritesOpen] = createSignal(true);
  const [openPullRequestsOpen, setOpenPullRequestsOpen] = createSignal(true);
  const favoritesData = useFavoritesData({
    entityType: ['chat', 'agent_session'],
  });
  const notifications = useGlobalNotificationSource();
  const favoriteSource = createFavoriteConversationsSource(
    () => favoritesData()?.favorites ?? [],
    () => props.ownerId
  );
  usePending('agents.favorites', favoriteSource.loading);
  const factsOf = (row: AgentConversationEntity) =>
    conversationFacts(row, props.modeForConversation(row), unreadFilterFn(row));
  const favorites = createMemo(() => {
    // Recent rows take precedence, including sessions just archived locally.
    const merged = new Map(
      [
        ...favoriteSource.entities(),
        ...props.conversations,
        ...props.archived,
      ].map((row) => [favoriteConversationIdentity(row), row])
    );
    const active = partitionArchived(
      [...merged.values()]
        .filter((row) => row.type === 'agent_session' || row.type === 'chat')
        .filter((row) => conversationMatchesSearch(row, props.search))
    ).conversations;
    const rows = new Map(
      active.map((row) => [
        favoriteConversationIdentity(row),
        withEntityNotifications(row, notifications),
      ])
    );
    return (favoritesData()?.favorites ?? [])
      .toSorted((left, right) => left.sortOrder - right.sortOrder)
      .flatMap((favorite) => {
        const row = rows.get(
          favoriteConversationIdentity({
            type: favorite.entityType,
            id: favorite.entityId,
          })
        );
        if (!row || !conversationMatchesFilters(factsOf(row), props.filters))
          return [];
        return [row];
      });
  });
  const showFavorites = () =>
    favorites().length > 0 ||
    favoriteSource.loading() ||
    favoriteSource.error();
  let searchInput: HTMLInputElement | undefined;
  const listState = createConversationList({
    conversations: () => props.conversations,
    archived: () => props.archived,
    filters: () => props.filters,
    sort: () => props.sort,
    factsOf,
    hasNextPage: () => props.hasNextPage,
    loading: () => props.loading,
    loadingNextPage: () => props.loadingNextPage,
    error: () => props.error,
    onLoadMore: props.onLoadMore,
    fill: () => 'conversations',
    openPullRequestOwnerId: () =>
      props.showOpenPullRequests ? props.ownerId : undefined,
  });
  const visibleCount = () =>
    listState.waiting().length +
    favorites().length +
    listState.openPullRequests().length +
    listState.conversations().length;
  const openPullRequests = listState.openPullRequests;
  // Open pinned sections share at most 75% of the height, so Conversations
  // keeps its header, controls and rows however many sections are pinned.
  const pinnedSectionCap = () => {
    const open = [
      listState.waiting().length > 0,
      favoritesOpen() && showFavorites(),
      openPullRequestsOpen() && openPullRequests().length > 0,
    ].filter(Boolean).length;
    return `${Math.min(40, 75 / Math.max(open, 1))}%`;
  };
  // Favorites also stay in their ordinary sections, like Chat and Tasks.
  // Each occurrence needs its own focus key, including collapsed-section state.
  const rowsOf = (section: string, rows: AgentConversationEntity[]) =>
    rows.map((conversation) => ({
      key: `${section}:${favoriteConversationIdentity(conversation)}`,
      conversation,
    }));
  const controller = createListController({
    items: () => [
      ...rowsOf('waiting', listState.waiting()),
      ...(openPullRequestsOpen()
        ? rowsOf('pull-request', openPullRequests())
        : []),
      ...(favoritesOpen() ? rowsOf('favorite', favorites()) : []),
      ...(conversationsOpen()
        ? rowsOf('conversation', listState.conversations())
        : []),
    ],
    getKey: (row) => row.key,
    isSelectable: () => false,
  });
  const listId = createUniqueId();
  const rowDomId = (key: string) => `${listId}-${key}`;
  let listRoot: HTMLDivElement | undefined;
  const list = toEntityActionListState({
    controller,
    getEntity: (row) => row.conversation,
    restoreFocus: (id) => {
      // Restore the same occurrence when a favorite also has an ordinary row.
      const row = controller.items.get(id ?? '') ?? controller.focus.item();
      if (row && (!id || row.key === id || row.conversation.id === id)) {
        const button = document.getElementById(rowDomId(row.key));
        if (button) {
          button.focus({ preventScroll: true });
          return;
        }
      }
      focusConversationRow(listRoot, id);
    },
  });
  useListInteractions({
    controller,
    scopeId: panel.splitHotkeyScope,
    enabled: () =>
      panel.isPanelActive() &&
      Boolean(
        listRoot
          ?.closest('[data-view-sidebar]')
          ?.contains(document.activeElement)
      ),
    scrollHandle: () => ({
      scrollToIndex: (index) => {
        const row = controller.items.at(index);
        if (!row) return;
        const button = document.getElementById(rowDomId(row.key));
        button?.focus({ preventScroll: true });
        button?.scrollIntoView({ block: 'nearest' });
      },
    }),
    navigation: {
      onBeforeMove: () => {
        const id = document.activeElement?.id;
        const prefix = `${listId}-`;
        if (id?.startsWith(prefix)) {
          controller.focus.set(id.slice(prefix.length), { reason: 'keyboard' });
        }
        return true;
      },
      onNavigate: (event) => {
        if (event.kind !== 'move' || event.direction !== 1 || !event.result)
          return;
        if (
          conversationsOpen() &&
          event.result.item.key.startsWith('conversation:') &&
          controller.items.count() - event.result.index - 1 <= 3 &&
          props.hasNextPage &&
          !props.loading &&
          !props.loadingNextPage &&
          !props.error
        )
          props.onLoadMore();
      },
    },
    activation: {
      // Navigation focuses the real row button; let its native Enter open it.
      shouldHandleKeyEvent: () => false,
    },
  });
  const changeSearchOpen = (open: boolean) => {
    setSearchOpen(open);
    if (!open) props.onSearchChange('');
    else {
      setConversationsOpen(true);
      queueMicrotask(() => searchInput?.focus());
    }
  };
  useViewControlHotkeys({
    scopeId: panel.splitHotkeyScope,
    enabled: panel.isPanelActive,
    search: {
      description: t('agentWork.searchAgentChats'),
      condition: () => props.activePage !== 'routines',
      run: () => {
        changeSearchOpen(true);
        return true;
      },
    },
  });
  const onScroll = (event: Event & { currentTarget: HTMLElement }) => {
    listState.loadMoreNearEnd(event.currentTarget);
  };
  const renderRows = (
    section: string,
    rows: AgentConversationEntity[],
    waiting = false
  ) => (
    <Key each={rowsOf(section, rows)} by="key">
      {(row) => (
        <ConversationContextMenu
          conversation={row().conversation}
          focusKey={row().key}
          list={list}
        >
          <ConversationRow
            domId={rowDomId(row().key)}
            conversation={row().conversation}
            mode={props.modeForConversation(row().conversation)}
            sort={props.sort}
            waiting={waiting}
            active={props.activeConversationId === row().conversation.id}
            actions={props.actions}
            onOpen={(event) =>
              props.onOpenConversation(row().conversation, event)
            }
          />
        </ConversationContextMenu>
      )}
    </Key>
  );
  const emptyText = () => {
    if (props.search.trim())
      return t('agentWork.noSearchMatches', { query: props.search.trim() });
    if (activeFilterCount(props.filters)) return t('agentWork.noFilterMatches');
    return t('agentWork.noConversations');
  };

  return (
    <MaybeSoupEntityActionDrawerManager>
      <AgentsSidebarRoot
        activePage={props.activePage}
        onOpenPage={props.onOpenPage}
      >
        <AgentsSidebarHeader
          search={props.search}
          searchOpen={searchOpen() || !!props.search}
          onSearchChange={props.onSearchChange}
          onSearchOpenChange={changeSearchOpen}
          focusResults={() => {
            const row = controller.items.at(0);
            if (!row) return;
            controller.focus.set(row.key, { reason: 'keyboard' });
            document.getElementById(rowDomId(row.key))?.focus();
          }}
          hasResults={() => controller.items.count() > 0}
          inputRef={(input) => {
            searchInput = input;
          }}
        />
        <ViewSidebar.Primary>
          <AgentCreateMenu
            onCreate={props.onCreateAgent}
            onRoutine={props.onCreateRoutine}
            onConversation={() => props.onOpenPage('new')}
          />
        </ViewSidebar.Primary>
        <ViewSidebar.Content
          ref={listRoot}
          tabIndex={-1}
          class="gap-2 overflow-hidden pt-2 outline-none"
          style={{ '--pinned-section-cap': pinnedSectionCap() }}
        >
          <Show when={listState.waiting().length > 0}>
            <section
              class="flex min-h-0 max-h-(--pinned-section-cap) shrink-0 flex-col"
              aria-label={t('agentWork.waitingOnYou')}
            >
              <ConversationSectionHeading
                title={t('agentWork.waitingOnYou')}
                count={listState.waiting().length}
                icon={<SessionStatusGlyph state="waiting" />}
              />
              <ViewSidebar.Nav
                class="min-h-0 shrink overflow-auto"
                onScroll={onScroll}
              >
                {renderRows('waiting', listState.waiting(), true)}
              </ViewSidebar.Nav>
            </section>
          </Show>
          <Show when={openPullRequests().length > 0}>
            <CollapsibleSection.Root
              open={openPullRequestsOpen()}
              onOpenChange={setOpenPullRequestsOpen}
              class={cn(
                'flex min-h-0 flex-col',
                openPullRequestsOpen()
                  ? 'max-h-(--pinned-section-cap)'
                  : 'shrink-0'
              )}
            >
              <CollapsibleSection.Header>
                <CollapsibleSection.Trigger>
                  <span>{t('agentWork.openPullRequests')}</span>
                  <span class="text-ink-extra-muted tabular-nums">
                    {openPullRequests().length}
                  </span>
                  <CollapsibleSection.Indicator />
                </CollapsibleSection.Trigger>
              </CollapsibleSection.Header>
              <CollapsibleSection.Content class="flex min-h-0 flex-col">
                <ViewSidebar.Nav
                  class="min-h-0 shrink overflow-auto"
                  aria-label={t('agentWork.openPullRequestsLabel')}
                  onScroll={onScroll}
                >
                  {renderRows('pull-request', openPullRequests())}
                </ViewSidebar.Nav>
              </CollapsibleSection.Content>
            </CollapsibleSection.Root>
          </Show>
          <Show when={showFavorites()}>
            <CollapsibleSection.Root
              open={favoritesOpen()}
              onOpenChange={setFavoritesOpen}
              class={cn(
                'flex min-h-0 flex-col',
                favoritesOpen() ? 'max-h-(--pinned-section-cap)' : 'shrink-0'
              )}
            >
              <CollapsibleSection.Header>
                <CollapsibleSection.Trigger>
                  <span>{t('agentWork.favorites')}</span>
                  <CollapsibleSection.Indicator />
                </CollapsibleSection.Trigger>
              </CollapsibleSection.Header>
              <CollapsibleSection.Content class="flex min-h-0 flex-col">
                <ViewSidebar.Nav
                  class="min-h-0 overflow-auto"
                  aria-label={t('agentWork.favorites')}
                >
                  {renderRows('favorite', favorites())}
                  <Show
                    when={favoriteSource.loading() && favorites().length === 0}
                  >
                    <ConversationSkeleton rows={3} />
                  </Show>
                  <Show when={favoriteSource.error()}>
                    <Button
                      variant="ghost"
                      size="sm"
                      onClick={() =>
                        fireAndForget(
                          favoriteSource.retry(),
                          'agents-favorites'
                        )
                      }
                    >
                      {t('agentWork.retryLoading')}
                    </Button>
                  </Show>
                </ViewSidebar.Nav>
              </CollapsibleSection.Content>
            </CollapsibleSection.Root>
          </Show>
          <CollapsibleSection.Root
            open={conversationsOpen()}
            onOpenChange={setConversationsOpen}
            class={cn(
              'flex min-h-0 flex-col',
              conversationsOpen() ? 'flex-1' : 'shrink-0'
            )}
          >
            <CollapsibleSection.Header>
              <CollapsibleSection.Trigger class="flex-1">
                <span>{t('agentWork.conversations')}</span>
                <CollapsibleSection.Indicator />
              </CollapsibleSection.Trigger>
              <div class="flex shrink-0 items-center gap-0.5 pr-1">
                <ConversationSortControl
                  value={props.sort}
                  onChange={props.onSortChange}
                />
                <ConversationFiltersControl
                  filters={props.filters}
                  onFilterChange={props.onFilterChange}
                  onClearFilters={props.onClearFilters}
                  showUnlistedRuns={props.showUnlistedRuns}
                  onShowUnlistedRunsChange={props.onShowUnlistedRunsChange}
                />
              </div>
            </CollapsibleSection.Header>
            <CollapsibleSection.Content class="flex min-h-0 flex-1 flex-col">
              <ViewSidebar.Nav
                class="min-h-0 flex-1 shrink overflow-auto"
                aria-label={t('agentWork.conversations')}
                aria-busy={props.loading || props.loadingNextPage}
                onScroll={onScroll}
              >
                {renderRows('conversation', listState.conversations())}
                <Show when={props.loading && visibleCount() === 0}>
                  <ConversationSkeleton />
                </Show>
                <Show when={props.error}>
                  <Button variant="ghost" size="sm" onClick={props.onRetry}>
                    {t('agentWork.retryLoading')}
                  </Button>
                </Show>
                <Show
                  when={!props.loading && !props.error && visibleCount() === 0}
                >
                  <p class="px-2 py-2 text-xs text-ink-muted">{emptyText()}</p>
                  <Show when={activeFilterCount(props.filters) > 0}>
                    <Button
                      variant="ghost"
                      size="sm"
                      onClick={props.onClearFilters}
                    >
                      {t('viewMenus.clearFilters')}
                    </Button>
                  </Show>
                </Show>
                <Show when={props.loadingNextPage}>
                  <ConversationSkeleton rows={3} />
                </Show>
              </ViewSidebar.Nav>
            </CollapsibleSection.Content>
          </CollapsibleSection.Root>
        </ViewSidebar.Content>
        <AgentsSidebarFooter />
      </AgentsSidebarRoot>
    </MaybeSoupEntityActionDrawerManager>
  );
}
