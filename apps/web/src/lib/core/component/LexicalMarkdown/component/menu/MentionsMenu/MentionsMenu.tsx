import { usePipelineMentionSource } from '@app/features/crm/pipeline-mentions';
import { useCrmContactMentionSource } from '@app/features/crm/record-adapter';
import { externalChatApi } from '@app/features/external-chat/queries/production-api';
import { useRoutineMentionSource } from '@app/features/routines/routine-mentions';
import { useAnalytics } from '@app/lib/analytics/analytics-context';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { globalSplitManager } from '@app/signal/splitLayout';
import type { BlockName } from '@core/block';
import { useMaybeBlockId, useMaybeBlockName } from '@core/block';
import { SUPPORTED_CHAT_ATTACHMENT_BLOCKS } from '@core/component/AI/constant/fileType';
import { type PortalScope, ScopedPortal } from '@core/component/ScopedPortal';
import { MenuScrollArea } from '@core/component/ScrollArea';
import {
  disableCrmContactSearch,
  enableWhatsappLinked,
  isFeatureEnabled,
} from '@core/constant/featureFlags';
import {
  type EntityBucket,
  type EntityItem,
  useQuickAccess,
} from '@core/context/quickAccess';
import { deduplicateContactItems } from '@core/context/quickAccess/crm-contacts';
import { exclude } from '@core/context/quickAccess/types';
import { useUserId } from '@core/context/user';
import clickOutside from '@core/directive/clickOutside';
import { isMobile } from '@core/mobile/isMobile';
import type { ChannelWithParticipants, IUser } from '@core/user';
import { useDateSearch } from '@core/util/dateSearch/useDateSearch';
import { flushableDebouncedDependent } from '@core/util/debounce';
import { fireAndForget } from '@core/util/fireAndForget';
import { createSelectionAnchor } from '@core/util/selection-anchor';
import { createSteadyFlag } from '@core/util/steady-flag';
import { useIsKeyPressActive } from '@core/util/useIsKeyPressActive';
import type { EmailEntity } from '@entity';
import { Telemetry } from '@macro-inc/observability';
import { useExternalChatsQuery } from '@queries/external-chats';
import { queryReadyGate } from '@queries/gate';
import type { HistoryItem as Item } from '@queries/history/history';
import { Key } from '@solid-primitives/keyed';
import { createLazyMemo } from '@solid-primitives/memo';
import { createVirtualizer } from '@tanstack/solid-virtual';
import { Surface } from '@ui';
import type { LexicalEditor } from 'lexical';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  For,
  on,
  onCleanup,
  onMount,
  Show,
  Suspense,
  untrack,
} from 'solid-js';
import { floatWithElement } from '../../../directive/floatWithElement';
import { floatWithSelection } from '../../../directive/floatWithSelection';
import { CLOSE_INLINE_SEARCH_COMMAND } from '../../../plugins';
import type { MenuOperations } from '../../../shared/inlineMenu';
import type {
  AgentSessionMentionItem,
  DateMentionItem,
  ExternalChatMentionItem,
  MentionItem,
  UserMentionRecord,
} from '../../../utils/mentionsUtils';
import { useMenuKeyboardNavigation } from '../useMenuKeyboardNavigation';
import { ItemBin } from './components/ItemBin';
import { MentionLoadingRows } from './components/MentionLoadingRows';
import { MentionRetryRow } from './components/MentionRetryRow';
import { MentionsMenuItem } from './components/MentionsMenuItem';
import { createMentionPageLoader } from './hooks/createMentionPageLoader';
import { useBookingLinkMention } from './hooks/useBookingLinkMention';
import { useCalendarEventMention } from './hooks/useCalendarEventMention';
import { useDatabaseRowMention } from './hooks/useDatabaseRowMention';
import { useEmailSearchMention } from './hooks/useEmailSearchMention';
import {
  useEntityMention,
  useEntityMentionFromList,
} from './hooks/useEntityMention';
import { type MentionPeople, useUsersMention } from './hooks/useUsersMention';
import type { BucketConfig, MentionBucketId } from './MentionsMenuController';
import { useMentionsMenuController } from './MentionsMenuController';
import { rankMentions } from './utils/mention-ranking';
import { createItemHandler } from './utils/mentionHandlers';
import { sortMobileMentions } from './utils/mobileSort';

const TARGET_ITEMS = 8;
const VIRTUAL_ITEM_HEIGHT = 36;
// Height consumed by Surface's p-px border (2px) + py-2 padding (16px)
const PANEL_DECORATION_HEIGHT = 18;
const MAX_CONTENT_HEIGHT = 256;
const DEFAULT_DOCUMENT_BUCKETS: EntityBucket[] = [
  'note',
  'task',
  'snippet',
  'document',
  'project',
  'chat',
  'database',
  'form',
  'initiative',
];
// Sources a menu lists only when its `sources` name them. A database row is
// still mentionable anywhere by pasting its link; only database cells list rows.
const OPT_IN_SOURCES: ReadonlySet<MentionBucketId> = new Set(['databaseRows']);

type MentionsMenuProps = {
  menu: MenuOperations;
  /** Undefined delegates to personal search; an empty list stays scoped empty. */
  users?: Accessor<MentionPeople | undefined>;
  transformUsers?: (users: readonly IUser[]) => IUser[];
  /** pass in custom entity items to replace quickAccess data (e.g. sandbox data for onboarding) */
  entities?: Accessor<EntityItem[]>;
  /** whether the menu checks against block boundary in floating middleware. uses floating-ui default if false. */
  useBlockBoundary?: boolean;
  portalScope?: PortalScope;
  /** Mounts the menu here instead of by `portalScope`. */
  portalMount?: HTMLElement;
  block?: BlockName;
  anchor?: HTMLElement | null;
  onUserMention?: (mention: UserMentionRecord) => void;
  onDocumentMention?: (item: Item | ChannelWithParticipants) => void;
  onEmailMention?: (item: EmailEntity) => void;
  disableMentionTracking?: boolean;
  /**
   * The document hosting the editor, which records inserted mentions.
   * Defaults to the enclosing legacy block, which routed documents lack.
   */
  sourceDocumentId?: string;
  /** whether to show open tabs as a bucket in the menu */
  showOpenTabs?: boolean;
  /** restrict which mention source buckets to show (e.g. ['users'] for user-only mentions); database rows show only when listed here */
  sources?: MentionBucketId[];
  /** Restrict the document bucket at the query source (e.g. task-only reference fields). */
  documentBuckets?: EntityBucket[];
  /** Scalar person fields cannot store group mentions. Defaults to true. */
  includeGroups?: boolean;
  /** Disable CRM references for fields that only store Macro user identities. */
  includeContacts?: boolean;
  /** Offer CRM contacts only after a typed search and skip company lookup. */
  searchContactsOnly?: boolean;
  /** Repeated cell editing opens immediately instead of animating each picker. */
  animate?: boolean;
  /**
   * Tab and Shift+Tab leave the menu instead of moving its highlight, with the
   * item they choose: the highlighted one once a search is typed or the
   * highlight has moved, as a select field's Tab chooses.
   */
  onTab?: (direction: 1 | -1, item: MentionItem | undefined) => void;
} & (
  | { editor: LexicalEditor; onPick?: never }
  | { editor?: never; anchor: HTMLElement; onPick: (item: MentionItem) => void }
);

export function MentionsMenu(props: MentionsMenuProps) {
  return (
    <Suspense fallback={null}>
      <MentionsMenuInner {...props} />
    </Suspense>
  );
}

function MentionsMenuInner(props: MentionsMenuProps) {
  const analytics = useAnalytics();

  const [searchTerm, flushSearchTerm] = flushableDebouncedDependent(
    props.menu.searchTerm,
    60
  );
  const activeSearchTerm = () => (props.menu.isOpen() ? searchTerm() : '');

  const hasCustomEntities = () => !!props.entities;
  const sessionsEnabled = () =>
    !hasCustomEntities() &&
    props.menu.isOpen() &&
    (!props.sources || props.sources.includes('agentSessions'));
  const quickAccess = hasCustomEntities() ? undefined : useQuickAccess();
  const sessionList = quickAccess?.useList({
    buckets: ['agent_session'],
    searchTerm: activeSearchTerm,
    enabled: sessionsEnabled,
  });
  const agentSessions = createLazyMemo((): AgentSessionMentionItem[] =>
    (sessionList?.items() ?? []).map((item) => ({
      ...item,
      kind: 'agentSession',
    }))
  );

  const allItems =
    props.entities ?? quickAccess!.useList(...exclude('person')).items;

  const { isKeypressActive } = useIsKeyPressActive();

  const legacyBlockId = useMaybeBlockId();
  const blockId = props.sourceDocumentId ?? legacyBlockId;

  const userMention = useUsersMention({
    users: props.users,
    transformUsers: props.transformUsers,
    searchTerm,
    isChannelBlock: props.block === 'channel',
    enabled: () =>
      props.menu.isOpen() &&
      (!props.sources || props.sources.includes('users')),
  });
  const { usersAndGroups, groups } = userMention;

  const customDocs = props.entities
    ? useEntityMentionFromList({
        items: props.entities,
        buckets: props.documentBuckets ?? DEFAULT_DOCUMENT_BUCKETS,
        searchTerm,
      })
    : undefined;

  const customChannels = props.entities
    ? useEntityMentionFromList({
        items: props.entities,
        buckets: ['channel', 'dm'],
        searchTerm,
      })
    : undefined;

  const customCompanies = props.entities
    ? useEntityMentionFromList({
        items: props.entities,
        buckets: ['crm_company'],
        searchTerm,
      })
    : undefined;

  const docsMention =
    customDocs ??
    useEntityMention({
      buckets: props.documentBuckets ?? DEFAULT_DOCUMENT_BUCKETS,
      searchTerm: activeSearchTerm,
      enabled: props.menu.isOpen,
    });
  const docs = docsMention.entities;

  const channelsMention =
    customChannels ??
    useEntityMention({
      buckets: ['channel', 'dm'],
      searchTerm: activeSearchTerm,
      enabled: props.menu.isOpen,
    });
  const channels = channelsMention.entities;

  const companiesEnabled = () => !props.searchContactsOnly;
  const companyMention =
    customCompanies ??
    useEntityMention({
      buckets: ['crm_company'],
      searchTerm: activeSearchTerm,
      enabled: () => props.menu.isOpen() && companiesEnabled(),
    });
  const sourceEnabled = (source: MentionBucketId) =>
    props.sources
      ? props.sources.includes(source)
      : !OPT_IN_SOURCES.has(source);
  const contactSearchDisabled = useFeatureFlag(disableCrmContactSearch);
  const contactsEnabled = () =>
    props.includeContacts !== false &&
    sourceEnabled('crm') &&
    !contactSearchDisabled().enabled &&
    (!props.searchContactsOnly ||
      (searchTerm().trim() !== '' && searchTerm() === props.menu.searchTerm()));
  const contactMention = props.entities
    ? {
        ...useEntityMentionFromList({
          items: props.entities,
          buckets: ['crm_contact'],
          searchTerm,
        }),
        users: () => [],
        windowKey: () => undefined,
      }
    : useCrmContactMentionSource(
        activeSearchTerm,
        () => props.menu.isOpen() && contactsEnabled(),
        () => false
      );

  const crmItems = createLazyMemo(() =>
    rankMentions(
      deduplicateContactItems([
        ...(companiesEnabled() ? (companyMention.entities() ?? []) : []),
        ...(contactsEnabled() ? (contactMention.entities() ?? []) : []),
      ]),
      searchTerm(),
      true
    )
  );
  const crmMention = {
    entities: crmItems,
    totalCount: () => crmItems().length,
    hasMore: () =>
      (companiesEnabled() && (companyMention.hasMore() ?? false)) ||
      (contactsEnabled() && (contactMention.hasMore() ?? false)),
    isLoadingMore: () =>
      (companiesEnabled() && (companyMention.isLoadingMore() ?? false)) ||
      (contactsEnabled() && (contactMention.isLoadingMore() ?? false)),
    loadMore: async () => {
      await Promise.all([
        companiesEnabled() && companyMention.loadMore(),
        contactsEnabled() && contactMention.loadMore(),
      ]);
    },
  };

  const {
    emails,
    totalCount: totalEmailCount,
    hasMore: hasMoreEmails,
    isLoadingMore: isLoadingMoreEmails,
    loadMore: loadMoreEmails,
  } = hasCustomEntities()
    ? {
        emails: () => [],
        totalCount: () => 0,
        hasMore: () => false,
        isLoadingMore: () => false,
        loadMore: async () => {},
      }
    : useEmailSearchMention({
        searchTerm: activeSearchTerm,
        enabled: () =>
          props.menu.isOpen() &&
          (!props.sources || props.sources.includes('emails')),
        recentWhenShort: () =>
          props.sources?.length === 1 && props.sources[0] === 'emails',
      });

  // A WhatsApp chat mentioned in a channel is shared with its members; only
  // its owner can do that, so only the viewer's own chats are offered.
  const externalChatsEnabled = () =>
    !hasCustomEntities() &&
    props.block === 'channel' &&
    props.menu.isOpen() &&
    isFeatureEnabled(enableWhatsappLinked) &&
    (!props.sources || props.sources.includes('externalChats'));
  const userId = useUserId();
  const externalChatsQuery = useExternalChatsQuery(externalChatApi, () =>
    externalChatsEnabled() ? (userId() ?? '') : ''
  );
  const externalChats = createLazyMemo((): ExternalChatMentionItem[] => {
    if (!externalChatsEnabled() || !queryReadyGate(externalChatsQuery))
      return [];
    const term = searchTerm().trim().toLocaleLowerCase();
    return externalChatsQuery.data
      .filter(
        (chat) =>
          chat.ownerId === userId() &&
          chat.name.toLocaleLowerCase().includes(term)
      )
      .map((chat) => ({
        kind: 'externalChat',
        id: chat.id,
        data: { id: chat.id, name: chat.name, provider: chat.provider },
      }));
  });

  // Mentioning a routine in a channel shares it with the channel's members.
  const routines = useRoutineMentionSource(
    searchTerm,
    () =>
      !hasCustomEntities() &&
      props.block === 'channel' &&
      props.menu.isOpen() &&
      (!props.sources || props.sources.includes('routines'))
  );

  // Mentioning a pipeline links to it and shares nothing.
  const pipelineMention = usePipelineMentionSource(
    searchTerm,
    () =>
      !hasCustomEntities() && props.menu.isOpen() && sourceEnabled('pipelines')
  );
  const pipelines = createLazyMemo(() =>
    rankMentions(pipelineMention.items(), searchTerm(), true)
  );

  const dateOptions = useDateSearch({ query: searchTerm });
  const dates = createLazyMemo((): DateMentionItem[] => {
    return dateOptions().map(
      (option): DateMentionItem => ({
        kind: 'date',
        id: `date-${option.id}`,
        data: option,
      })
    );
  });

  // Every composer mounts this menu closed; fetch only once it opens.
  const bookingLinksEnabled = () =>
    props.menu.isOpen() &&
    !hasCustomEntities() &&
    (!props.sources || props.sources.includes('bookingLinks'));
  const { bookingLinks } = useBookingLinkMention({
    enabled: bookingLinksEnabled,
    searchTerm,
  });
  const { events: calendarEvents } = useCalendarEventMention({
    enabled: () =>
      props.menu.isOpen() &&
      !hasCustomEntities() &&
      (!props.sources || props.sources.includes('calendarEvents')),
    searchTerm,
  });

  const databaseRowMention = useDatabaseRowMention({
    enabled: () =>
      props.menu.isOpen() &&
      !hasCustomEntities() &&
      sourceEnabled('databaseRows'),
    searchTerm: activeSearchTerm,
  });
  const databaseRows = databaseRowMention.rows;

  const openTabs = createLazyMemo(() => {
    const splitManager = globalSplitManager();
    if (!splitManager) return [];

    const splits = splitManager.splits();
    const allItems_ = allItems();

    const tabItems: EntityItem[] = [];
    const seenKeys = new Set<string>();

    for (const split of splits) {
      if (
        split.content.type === 'component' ||
        (props.block === 'chat' &&
          !SUPPORTED_CHAT_ATTACHMENT_BLOCKS.includes(split.content.type))
      ) {
        continue;
      }

      if (split.content.id === blockId) continue;

      const key = `${split.content.type}:${split.content.id}`;
      if (seenKeys.has(key)) continue;

      seenKeys.add(key);

      const item = allItems_.find((item) => item.id === split.content.id);
      if (!item || item.kind !== 'entity') continue;
      tabItems.push(item);
    }

    return tabItems;
  });

  const [menuOpen, setMenuOpen] = [props.menu.isOpen, props.menu.setIsOpen];

  // Whether the person moved the highlight since the last search, which makes
  // the highlighted item Tab's choice.
  let highlightMoved = false;
  const setSelectedIndexFromMouse = (index: number) => {
    if (isKeypressActive()) return;
    highlightMoved = true;
    controller.selectItem(index);
    selectionAnchor.hold();
  };

  const [mountSelection, setMountSelection] = createSignal<Selection | null>();

  const mentionUsers = () =>
    (usersAndGroups() ?? []).filter(
      (item) => props.includeGroups !== false || item.kind !== 'group'
    );
  const peopleWindowKey = () => {
    if (userMention.isLoading()) return;
    return userMention.windowKey();
  };
  // "No results" is a statement about the typed term. Until the list has
  // caught up with it and the slower sources have answered, say so instead.
  const stillSearching = () =>
    searchTerm() !== props.menu.searchTerm() ||
    (sourceEnabled('users') && userMention.isLoading()) ||
    (sourceEnabled('emails') && isLoadingMoreEmails()) ||
    (sourceEnabled('databaseRows') &&
      !hasCustomEntities() &&
      databaseRowMention.isLoading()) ||
    (contactsEnabled() &&
      'isLoading' in contactMention &&
      contactMention.isLoading()) ||
    pipelineMention.isLoading();
  const waitingForPeople = () =>
    sourceEnabled('users') && userMention.waitingForPeople();
  // A conversation mentions only its own people: a name none of them has
  // says so, rather than leaving People missing beside, say, that person's
  // DM in Channels.
  const peopleNote = () =>
    userMention.noMemberMatches() ? t('common.onlyParticipants') : undefined;
  const retryPeople = () =>
    fireAndForget(userMention.retryPeople(), 'mentions-menu');
  // People keeps its place while its first answer loads, so the sections
  // listed below it don't move when people land. A menu whose other sections
  // can't list anything for the query (Booking Links answer only an empty
  // one) has nothing to push down and says it is searching instead.
  const listsOtherSources = () =>
    !props.sources ||
    props.sources.some(
      (source) =>
        source !== 'users' &&
        (source !== 'bookingLinks' || searchTerm().trim() === '')
    );
  const peopleHolding = () =>
    userMention.holdsRows() || (waitingForPeople() && listsOtherSources());
  const mobileAllItems = createLazyMemo((): MentionItem[] => {
    const users = sourceEnabled('users') ? mentionUsers() : [];
    // Phones pin people above every other row and rank the rest around them,
    // so the list waits for its people instead of moving when they land.
    if (waitingForPeople()) return users;
    const combined: MentionItem[] = [
      ...(sourceEnabled('bookingLinks') ? bookingLinks() : []),
      ...users,
      ...(sourceEnabled('documents') ? (docs() ?? []) : []),
      ...(sourceEnabled('databaseRows') ? databaseRows() : []),
      ...(sourceEnabled('channels') ? (channels() ?? []) : []),
      ...externalChats(),
      ...routines(),
      ...(sourceEnabled('agentSessions') ? agentSessions() : []),
      ...(sourceEnabled('crm') ? crmMention.entities() : []),
      ...pipelines(),
      ...(sourceEnabled('emails') ? (emails() ?? []) : []),
      ...(sourceEnabled('calendarEvents') ? calendarEvents() : []),
      ...(sourceEnabled('dates') ? (dates() ?? []) : []),
    ];
    return sortMobileMentions(combined, searchTerm(), users, true);
  });

  const bucketConfigs = createLazyMemo((): BucketConfig[] => {
    // Binning and pagination read these eagerly, outside the menu's Show.
    // Keep closed composers from gathering and ranking mention candidates.
    if (!menuOpen()) return [];

    if (isMobile()) {
      return [
        {
          id: 'all',
          label: 'All',
          windowKey: peopleWindowKey,
          getData: mobileAllItems,
          // Everything below the people waits with them.
          holding: waitingForPeople,
          failed: () => sourceEnabled('users') && userMention.peopleFailed(),
          retry: retryPeople,
          note: () => (sourceEnabled('users') ? peopleNote() : undefined),
          getFullCount: () =>
            (sourceEnabled('bookingLinks') ? bookingLinks().length : 0) +
            (sourceEnabled('users') ? mentionUsers().length : 0) +
            (sourceEnabled('documents') ? docsMention.totalCount() : 0) +
            (sourceEnabled('databaseRows') ? databaseRows().length : 0) +
            (sourceEnabled('agentSessions') ? agentSessions().length : 0) +
            (sourceEnabled('channels') ? channelsMention.totalCount() : 0) +
            externalChats().length +
            routines().length +
            (sourceEnabled('crm') ? crmMention.totalCount() : 0) +
            pipelines().length +
            (sourceEnabled('emails') ? totalEmailCount() : 0) +
            (sourceEnabled('calendarEvents') ? calendarEvents().length : 0) +
            (sourceEnabled('dates') ? (dates()?.length ?? 0) : 0),
          // Its hidden rows are not paged in while it waits.
          hasMore: () =>
            !waitingForPeople() &&
            ((sourceEnabled('users') && userMention.hasMore()) ||
              (sourceEnabled('documents') && docsMention.hasMore()) ||
              (sourceEnabled('channels') && channelsMention.hasMore()) ||
              (sourceEnabled('crm') && crmMention.hasMore()) ||
              (sourceEnabled('emails') && hasMoreEmails())),
          isLoadingMore: () =>
            (sourceEnabled('users') && userMention.isLoadingMore()) ||
            (sourceEnabled('documents') && docsMention.isLoadingMore()) ||
            (sourceEnabled('channels') && channelsMention.isLoadingMore()) ||
            (sourceEnabled('crm') && crmMention.isLoadingMore()) ||
            (sourceEnabled('emails') && isLoadingMoreEmails()),
          loadMore: async () => {
            await Promise.all([
              sourceEnabled('users') && userMention.loadMore(),
              sourceEnabled('documents') && docsMention.loadMore(),
              sourceEnabled('channels') && channelsMention.loadMore(),
              sourceEnabled('crm') && crmMention.loadMore(),
              sourceEnabled('emails') && loadMoreEmails(),
            ]);
          },
        },
      ];
    }

    // Booking links arrive from the network after the menu opens; listed below
    // People they never push down the row Macro leads with. Phones pin People
    // rows above the rest of their one ranked list instead.
    const buckets: BucketConfig[] = [
      {
        id: 'users',
        windowKey: peopleWindowKey,
        label:
          props.includeGroups !== false && groups().length > 0
            ? 'People & Groups'
            : 'People',
        getData: mentionUsers,
        getFullCount: () => mentionUsers().length,
        hasMore: userMention.hasMore,
        isLoadingMore: userMention.isLoadingMore,
        loadMore: userMention.loadMore,
        holding: peopleHolding,
        failed: userMention.peopleFailed,
        retry: retryPeople,
        note: peopleNote,
      },
      {
        id: 'bookingLinks',
        label: 'Booking Links',
        getData: bookingLinks,
        getFullCount: () => bookingLinks().length,
      },
      {
        id: 'documents',
        label: 'Documents, Agents, & Tasks',
        getData: () => docs() ?? [],
        getFullCount: docsMention.totalCount,
        hasMore: docsMention.hasMore,
        isLoadingMore: docsMention.isLoadingMore,
        loadMore: docsMention.loadMore,
      },
      {
        id: 'databaseRows',
        label: 'Database rows',
        getData: databaseRows,
        getFullCount: () => databaseRows().length,
      },
      {
        id: 'channels',
        label: 'Channels',
        getData: () => channels() ?? [],
        getFullCount: channelsMention.totalCount,
        hasMore: channelsMention.hasMore,
        isLoadingMore: channelsMention.isLoadingMore,
        loadMore: channelsMention.loadMore,
      },
      {
        id: 'externalChats',
        label: 'WhatsApp chats',
        getData: externalChats,
        getFullCount: () => externalChats().length,
      },
      {
        id: 'routines',
        label: 'Routines',
        getData: routines,
        getFullCount: () => routines().length,
      },
      {
        id: 'agentSessions',
        label: 'Recent agent sessions',
        getData: agentSessions,
        getFullCount: () => agentSessions().length,
      },
      {
        id: 'crm',
        label: companiesEnabled()
          ? t('common.contactsAndCompanies')
          : t('crm.pipelineTrackContacts'),
        getData: crmMention.entities,
        getFullCount: crmMention.totalCount,
        hasMore: crmMention.hasMore,
        isLoadingMore: crmMention.isLoadingMore,
        loadMore: crmMention.loadMore,
      },
      {
        id: 'pipelines',
        label: t('crm.pipelines'),
        getData: pipelines,
        getFullCount: () => pipelines().length,
      },
      {
        id: 'emails',
        label: 'Emails',
        getData: () => emails() ?? [],
        getFullCount: totalEmailCount,
        hasMore: hasMoreEmails,
        isLoadingMore: isLoadingMoreEmails,
        loadMore: loadMoreEmails,
      },
      {
        id: 'calendarEvents',
        label: 'Calendar events',
        getData: calendarEvents,
        getFullCount: () => calendarEvents().length,
      },
      {
        id: 'dates',
        label: 'Dates',
        getData: () => dates() ?? [],
        getFullCount: () => dates()?.length ?? 0,
      },
    ];

    if (props.showOpenTabs) {
      buckets.unshift({
        id: 'openTabs',
        label: 'Open Tabs',
        getData: () => openTabs() ?? [],
        getFullCount: () => openTabs()?.length ?? 0,
      });
    }

    const sourcesFilter = props.sources;
    const filtered = sourcesFilter
      ? buckets.filter((bucket) => sourcesFilter.includes(bucket.id))
      : buckets;

    return filtered.filter(
      (bucket) =>
        bucket.getFullCount() > 0 ||
        bucket.hasMore?.() ||
        bucket.holding?.() ||
        bucket.failed?.() ||
        bucket.note?.() !== undefined
    );
  });

  const controller = useMentionsMenuController(bucketConfigs, {
    ignoredIds: () => (blockId ? [blockId] : []),
    targetItems: TARGET_ITEMS,
  });

  // Sources answer within tens of milliseconds of most keystrokes. The
  // searching label appears only for a search that is really taking a while,
  // then stays long enough to read; until then the previous label stays, so
  // nothing flashes between keystrokes.
  const searchingShown = createSteadyFlag(stillSearching);
  const emptyLabel = createMemo<string>((shown) => {
    // A label belongs to one run of empty lists. Once rows are listed or the
    // menu closes, the next empty list starts without it.
    if (!menuOpen() || controller.combinedItems().length > 0) return '\u00a0';
    if (searchingShown()) return t('commandMenu.searching');
    return stillSearching() ? shown : t('commandMenu.noResults');
  }, '\u00a0');

  // Rows keep arriving from several sources after typing stops. The highlight
  // follows the row the user moved to; a new search term starts from the top.
  const selectionAnchor = createSelectionAnchor({
    items: controller.combinedItems,
    key: (item) => `${item.kind}:${item.id}`,
    scope: () => `${controller.viewAllMode() ?? ''}\n${activeSearchTerm()}`,
    selectedIndex: controller.selectedIndex,
    setSelectedIndex: (index) => controller.selectItem(index),
  });
  createEffect(
    // Set the index itself: the list is often still empty at this moment.
    on(
      activeSearchTerm,
      () => {
        highlightMoved = false;
        controller.setSelectedIndex(0);
      },
      { defer: true }
    )
  );
  // While People keeps rows for people still loading, the highlighted row is
  // held by identity, so the people landing above it don't change what Enter
  // picks.
  createEffect(() => {
    if (controller.loadingRows('users') > 0 && controller.selectedItem())
      selectionAnchor.hold();
  });

  const [escapeSpaceState, setEscapeSpaceState] = createSignal<
    'start' | 'single' | null
  >('start');

  createEffect(() => {
    if (!menuOpen()) {
      setEscapeSpaceState('start');
      controller.reset();
    }
  });

  const itemActionHandler = props.editor
    ? createItemHandler({
        editor: props.editor,
        blockName: useMaybeBlockName(),
        blockId,
        onUserMention: props.onUserMention,
        onDocumentMention: props.onDocumentMention,
        onEmailMention: props.onEmailMention,
        disableMentionTracking: props.disableMentionTracking,
      })
    : undefined;

  /**
   * Agents whose runtime is away are listed but not pickable: a mention
   * inserted here would sit in the message unanswered until the machine comes
   * back, which reads as the agent ignoring you. The flag rides on the user
   * entry so this menu needs no view of runtimes.
   */
  const isOffline = (item: MentionItem) =>
    item.kind === 'user' && item.data.offline === true;
  const itemAction = async (item: MentionItem) => {
    if (isOffline(item)) return;
    analytics.track('mentions_menu_use', { itemType: item.kind });
    if (props.onPick) props.onPick(item);
    else await itemActionHandler?.(item);
  };

  createEffect(() => {
    if (props.anchor) return;
    if (menuOpen()) {
      setMountSelection(document.getSelection());
      controller.reset();
      if (isMobile()) {
        controller.viewAll('all');
      }
    } else {
      setMountSelection(null);
    }
  });

  const closeMenu = () => {
    props.editor?.dispatchCommand(CLOSE_INLINE_SEARCH_COMMAND, undefined);
    setMenuOpen(false);
  };

  // Phones only show the full list, so there is no grouped view to go back to.
  const canExitViewAll = () => controller.isViewAllMode() && !isMobile();

  const onTab = props.onTab;
  useMenuKeyboardNavigation({
    isActive: menuOpen,
    onUp: () => {
      highlightMoved = true;
      controller.selectPrev();
      selectionAnchor.hold();
    },
    onDown: () => {
      highlightMoved = true;
      controller.selectNext();
      selectionAnchor.hold();
    },
    onTab:
      onTab &&
      ((event) => {
        flushSearchTerm();
        const highlighted =
          highlightMoved || props.menu.searchTerm().trim()
            ? controller.selectedItem()
            : undefined;
        const item =
          highlighted && !isOffline(highlighted) ? highlighted : undefined;
        if (item) analytics.track('mentions_menu_use', { itemType: item.kind });
        onTab(event.shiftKey ? -1 : 1, item);
      }),
    onLeft: () => {
      if (canExitViewAll()) {
        controller.exitViewAll();
      }
    },
    onRight: () => {
      if (!controller.isViewAllMode()) {
        const currentCategory = controller.selectedCategory();
        if (currentCategory) {
          const category = controller.getBucket(currentCategory);
          if (
            controller.canViewAllForCategory(currentCategory) ||
            category?.hasMore?.()
          ) {
            controller.viewAll(currentCategory);
          }
        }
      }
    },
    onSelect: () => {
      // The list trails the typed term by the debounce. Bring it up to date
      // and act at once: a deferred pick is lost if the person keeps typing.
      flushSearchTerm();
      const selectedItem = controller.selectedItem();
      // Keep the menu open on an offline agent so Enter reads as "not that
      // one" rather than silently dismissing with nothing inserted.
      if (selectedItem && isOffline(selectedItem)) return;
      if (selectedItem) {
        itemAction(selectedItem).catch((error) =>
          Telemetry.error(error, {
            surface: 'mentions-menu',
            itemKind: selectedItem.kind,
          })
        );
      } else {
        closeMenu();
      }
      props.menu.setSearchTerm('');
      setMenuOpen(false);
    },
    onClose: () => {
      if (canExitViewAll()) {
        controller.exitViewAll();
      } else {
        closeMenu();
      }
    },
    onSpace: () => {
      switch (escapeSpaceState()) {
        case 'single':
        case 'start':
          closeMenu();
          return true;
        case null:
          setEscapeSpaceState('single');
          return false;
      }
      return false;
    },
    onOtherKey: () => {
      setEscapeSpaceState(null);
    },
  });

  const focusOut = () => {
    closeMenu();
  };

  onMount(() => {
    document.addEventListener('focusout', focusOut);
    onCleanup(() => {
      document.removeEventListener('focusout', focusOut);
    });
  });

  const maybeLoadMentionPage = createMentionPageLoader();
  createEffect(() => {
    const items = controller.combinedItems();
    if (!items) return;

    const viewAllMode = controller.viewAllMode();
    const activeBucket = viewAllMode
      ? controller.getBucket(viewAllMode)
      : undefined;
    maybeLoadMentionPage({
      bucket: activeBucket,
      query: activeSearchTerm(),
      selectedIndex: controller.selectedIndex(),
      itemCount: items.length,
    });
    if (controller.selectedIndex() >= items.length) {
      controller.selectItem(items.length - 1);
    }
  });

  const handleViewAll = (binType: string) => {
    controller.viewAll(binType);
  };

  const handleBackToAll = () => {
    controller.exitViewAll();
  };

  const viewAllCategoryLabel = () => {
    const mode = controller.viewAllMode();
    if (!mode) return 'Items';
    const bucket = bucketConfigs().find((b) => b.id === mode);
    if (!bucket) return 'Items';
    return `${bucket.label} (${bucket.getFullCount()})`;
  };

  const activeViewAllBucket = () => {
    const mode = controller.viewAllMode();
    return mode ? controller.getBucket(mode) : undefined;
  };
  const viewAllHolding = () => activeViewAllBucket()?.holding?.() ?? false;
  const viewAllFailed = () => activeViewAllBucket()?.failed?.() ?? false;
  const viewAllEmpty = () =>
    controller.combinedItems().length === 0 &&
    !viewAllHolding() &&
    !viewAllFailed() &&
    activeViewAllBucket()?.note?.() === undefined;

  const visibleBuckets = createMemo(() => {
    const currentBins = controller.bins();
    const seenIds = new Set<string>(blockId ? [blockId] : []);
    let cumulativeIndex = 0;

    return bucketConfigs()
      .filter(
        (config) =>
          (currentBins[config.id] || 0) > 0 ||
          config.hasMore?.() ||
          controller.loadingRows(config.id) > 0 ||
          config.failed?.() ||
          config.note?.() !== undefined
      )
      .map((config) => {
        const bucketLimit = currentBins[config.id] || 0;
        const bucketItems: ReturnType<typeof config.getData> = [];

        for (const item of config.getData()) {
          if (bucketItems.length >= bucketLimit) break;
          if (seenIds.has(item.id)) continue;
          seenIds.add(item.id);
          bucketItems.push(item);
        }

        const startIndex = cumulativeIndex;
        cumulativeIndex += bucketItems.length;
        return { config, bucketItems, startIndex };
      });
  });

  const clickOutsideHandler = (e: MouseEvent) => {
    e.stopPropagation();
    props.editor?.dispatchCommand(CLOSE_INLINE_SEARCH_COMMAND, undefined);
    setMenuOpen(false);
  };

  const [menuAvailableHeight, setMenuAvailableHeight] = createSignal<
    number | undefined
  >(undefined);

  // Height available for scrollable content after subtracting Surface decorations.
  // Capped at 256px (16rem) to preserve desktop behavior, and floored at 0.
  const contentMaxHeight = () => {
    const h = menuAvailableHeight();
    if (h === undefined) return undefined;
    return Math.min(
      MAX_CONTENT_HEIGHT,
      Math.max(0, h - PANEL_DECORATION_HEIGHT)
    );
  };

  // A list holding rows back fills the rest of its height with loading rows:
  // a menu above the caret would otherwise grow upward as they land.
  const viewAllLoadingHeight = () => {
    if (!viewAllHolding()) return 0;
    const listed = controller.combinedItems().length * VIRTUAL_ITEM_HEIGHT;
    return Math.max(0, (contentMaxHeight() ?? MAX_CONTENT_HEIGHT) - listed);
  };

  const floatWithElementProps = () =>
    props.anchor
      ? {
          element: () => props.anchor,
          useBlockBoundary: props.useBlockBoundary,
        }
      : undefined;

  const floatWithSelectionProps = () =>
    !props.anchor
      ? {
          selection: untrack(mountSelection),
          reactiveOnContainer: props.editor?.getRootElement(),
          useBlockBoundary: props.useBlockBoundary,
          onAvailableHeight: setMenuAvailableHeight,
          fullHeight: MAX_CONTENT_HEIGHT + PANEL_DECORATION_HEIGHT,
        }
      : undefined;

  return (
    <Show when={menuOpen()}>
      <ScopedPortal scope={props.portalScope} mount={props.portalMount}>
        <div
          data-holds-prompts
          class="flex flex-col w-96 max-w-[calc(100cqw-1rem-2px)] cursor-default select-none z-modal-content"
          classList={{ 'menu-open-animation': props.animate !== false }}
          on:touchstart={(e) => e.stopPropagation()}
          onPointerDown={(event) => {
            if (props.onPick) event.preventDefault();
          }}
          onMouseDown={(event) => {
            if (props.onPick) event.preventDefault();
          }}
          ref={(el) => {
            floatWithElement(el, floatWithElementProps);
            floatWithSelection(el, floatWithSelectionProps);
            clickOutside(el, () => clickOutsideHandler);
          }}
        >
          {/* floatWithSelection caps this element at the room beside the
              caret. The column lets the list shrink and scroll to fit that
              room, so a tall menu never spills over the text being typed. */}
          <Surface
            depth={2}
            hideBorder
            class="menu-surface flex flex-col rounded-xl pt-2 pb-1.5"
          >
            <Show
              when={controller.viewAllMode()}
              fallback={
                <Show
                  when={visibleBuckets().length > 0}
                  fallback={
                    <div class="px-2 text-ink-extra-muted">{emptyLabel()}</div>
                  }
                >
                  <MenuScrollArea>
                    <Key
                      each={visibleBuckets()}
                      by={(bucket) => bucket.config.id}
                    >
                      {(bucket, idx) => (
                        <>
                          <Show when={idx() > 0}>
                            <div class="w-full mt-4 border-b border-edge-muted mb-2" />
                          </Show>
                          <ItemBin
                            label={bucket().config.label}
                            binType={bucket().config.id}
                            totalCount={bucket().config.getFullCount()}
                            showingCount={bucket().bucketItems.length}
                            isNextPage={bucket().config.hasMore}
                            onViewAll={handleViewAll}
                            isSelected={
                              controller.selectedCategory() ===
                              bucket().config.id
                            }
                          >
                            <Show when={bucket().config.note?.()}>
                              {(note) => <MentionNote text={note()} />}
                            </Show>
                            <Key each={bucket().bucketItems} by="id">
                              {(item, i) => (
                                <MentionsMenuItem
                                  item={item()}
                                  index={bucket().startIndex + i()}
                                  selected={
                                    bucket().startIndex + i() ===
                                    controller.selectedIndex()
                                  }
                                  itemAction={itemAction}
                                  setIndex={setSelectedIndexFromMouse}
                                  setOpen={setMenuOpen}
                                  offline={isOffline(item())}
                                />
                              )}
                            </Key>
                            <Show
                              when={controller.loadingRows(bucket().config.id)}
                            >
                              {(count) => (
                                <MentionLoadingRows
                                  count={count()}
                                  label={t('common.loadingPeople')}
                                  blank={!userMention.showsLoading()}
                                />
                              )}
                            </Show>
                            <Show when={bucket().config.failed?.()}>
                              <MentionRetryRow
                                message={t('common.peopleUnavailable')}
                                onRetry={() => bucket().config.retry?.()}
                              />
                            </Show>
                          </ItemBin>
                        </>
                      )}
                    </Key>
                  </MenuScrollArea>
                </Show>
              }
            >
              <Show when={!isMobile()}>
                <div class="px-2 pb-2">
                  <div class="flex items-center justify-between">
                    <span class="text-xs font-medium text-ink-muted">
                      {viewAllCategoryLabel()}
                    </span>
                    <button
                      type="button"
                      class="text-xs font-medium text-ink-muted hover:text-ink hover:underline flex items-center gap-1"
                      onMouseDown={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                      }}
                      onClick={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        handleBackToAll();
                      }}
                    >
                      <div class="p-0.5 px-1 -my-2 bg-surface text-ink border border-edge-muted rounded-xs text-xs">
                        ←
                      </div>
                      Back to everything
                    </button>
                  </div>
                </div>
              </Show>
              <Show when={activeViewAllBucket()?.note?.()}>
                {(note) => <MentionNote text={note()} />}
              </Show>
              <Show when={viewAllEmpty()}>
                <div class="px-2 text-ink-extra-muted">{emptyLabel()}</div>
              </Show>
              <VirtualizedItemList
                items={controller.combinedItems()}
                selectedIndex={controller.selectedIndex()}
                itemAction={itemAction}
                offline={isOffline}
                setIndex={setSelectedIndexFromMouse}
                setOpen={setMenuOpen}
                maxHeight={contentMaxHeight()}
                windowKey={activeViewAllBucket()?.windowKey?.()}
                hasMore={activeViewAllBucket()?.hasMore?.() ?? false}
                isLoadingMore={
                  activeViewAllBucket()?.isLoadingMore?.() ?? false
                }
                onEndReached={() => {
                  fireAndForget(
                    activeViewAllBucket()?.loadMore?.(),
                    'mentions-menu'
                  );
                }}
              />
              <Show when={viewAllLoadingHeight()}>
                {(height) => (
                  <div
                    class="overflow-hidden"
                    style={{ height: `${height()}px` }}
                  >
                    <MentionLoadingRows
                      count={Math.ceil(height() / VIRTUAL_ITEM_HEIGHT)}
                      label={t('common.loading')}
                      rowClass="h-9 sm:h-9"
                      blank={!userMention.showsLoading()}
                    />
                  </div>
                )}
              </Show>
              <Show when={viewAllFailed()}>
                <MentionRetryRow
                  message={t('common.peopleUnavailable')}
                  onRetry={() => activeViewAllBucket()?.retry?.()}
                />
              </Show>
            </Show>
          </Surface>
        </div>
      </ScopedPortal>
    </Show>
  );
}

/** A line about a category's rows, such as who it can list. */
function MentionNote(props: { text: string }) {
  return (
    <div role="note" class="mx-1.5 p-1.5 text-xs text-ink-muted">
      {props.text}
    </div>
  );
}

function VirtualizedItemList(props: {
  items: MentionItem[];
  selectedIndex: number;
  itemAction: (item: MentionItem) => void;
  /** Whether an item's agent runtime is away; such rows are not pickable. */
  offline: (item: MentionItem) => boolean;
  setIndex: (index: number) => void;
  setOpen: (open: boolean) => void;
  maxHeight?: number;
  windowKey?: string;
  hasMore: boolean;
  isLoadingMore: boolean;
  onEndReached: () => void;
}) {
  let scrollContainerRef: HTMLDivElement | undefined;

  const virtualizer = createVirtualizer({
    get count() {
      return props.items.length;
    },
    getScrollElement: () => scrollContainerRef ?? null,
    estimateSize: () => VIRTUAL_ITEM_HEIGHT,
    overscan: 5,
  });

  createEffect(
    on(
      () => props.windowKey,
      (key, previous) => {
        if (
          key !== undefined &&
          previous !== undefined &&
          key !== previous &&
          scrollContainerRef
        )
          scrollContainerRef.scrollTop = 0;
      }
    )
  );

  // Scroll selected item into view
  createEffect(() => {
    const index = props.selectedIndex;
    const itemCount = untrack(() => props.items.length);
    if (index >= 0 && index < itemCount) {
      virtualizer.scrollToIndex(index, { align: 'auto' });
    }
  });

  // Read the next page when the end of the list is in view: on scroll, and
  // whenever a page lands still short of the end. A window with only group
  // headings (no matching people yet) keeps reading until one matches or the
  // directory ends.
  const loadNearEnd = () => {
    if (!scrollContainerRef || !props.hasMore || props.isLoadingMore) return;
    const target = scrollContainerRef;
    const remaining =
      target.scrollHeight - target.scrollTop - target.clientHeight;
    if (remaining <= VIRTUAL_ITEM_HEIGHT * 5) props.onEndReached();
  };
  createEffect(
    on(
      [
        () => props.items.length,
        () => props.hasMore,
        () => props.isLoadingMore,
      ],
      loadNearEnd
    )
  );

  return (
    <MenuScrollArea
      ref={scrollContainerRef}
      onScroll={loadNearEnd}
      style={{
        'max-height':
          props.maxHeight !== undefined ? `${props.maxHeight}px` : '16rem',
      }}
    >
      <div
        style={{
          height: `${virtualizer.getTotalSize()}px`,
          width: '100%',
          position: 'relative',
        }}
      >
        <For each={virtualizer.getVirtualItems()}>
          {(virtualRow) => {
            const item = () => props.items[virtualRow.index];
            return (
              <Show when={item()}>
                {(currentItem) => (
                  <div
                    class="ph-no-capture"
                    style={{
                      position: 'absolute',
                      top: 0,
                      left: 0,
                      width: '100%',
                      height: `${virtualRow.size}px`,
                      transform: `translateY(${virtualRow.start}px)`,
                    }}
                  >
                    <MentionsMenuItem
                      item={currentItem()}
                      index={virtualRow.index}
                      selected={virtualRow.index === props.selectedIndex}
                      itemAction={props.itemAction}
                      setIndex={props.setIndex}
                      setOpen={props.setOpen}
                      offline={props.offline(currentItem())}
                      disableScrollIntoView
                    />
                  </div>
                )}
              </Show>
            );
          }}
        </For>
      </div>
    </MenuScrollArea>
  );
}
