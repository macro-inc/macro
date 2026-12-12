import { t } from '@app/lib/i18n';
import { useInfiniteScrollSentinel } from '@app/lib/primitives/infinite-scroll-sentinel';
import { isBotPrincipalId } from '@core/constant/macroAgent';
import { useEmail, useUserId } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { emailToId, useAugmentUserWithDmActivity } from '@core/user';
import {
  capPeople,
  rankAgentsAfterPeople,
} from '@core/user/people-before-agents';
import type { IUser } from '@core/user/types';
import { fireAndForget } from '@core/util/fireAndForget';
import { createFreshSearch } from '@core/util/freshSort';
import { preserveOrderedWindow } from '@core/util/ordered-window';
import { createSelectionAnchor } from '@core/util/selection-anchor';
import { useKeyPressed } from '@core/util/useKeyPressed';
import { useSelectedFirst } from '@core/util/useSelectedFirst';
import { createEmailsInfiniteQuery, type EmailEntity } from '@entity';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import { useSearchInputFocus } from '@property/utils';
import { usePinnedContactUsers } from '@queries/contacts/use-directory';
import {
  useSearchSoupQuery,
  validateSearchServiceText,
} from '@queries/soup/search';
import type { EntityType } from '@service-properties/generated/schemas/entityType';
import { debounce } from '@solid-primitives/scheduled';
import { Button, cn, inputClasses } from '@ui';
import * as EmailValidator from 'email-validator';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  createUniqueId,
  type JSX,
  on,
  Show,
} from 'solid-js';
import { Virtualizer, type VirtualizerHandle } from 'virtua/solid';
import { PickerRowsSkeleton } from '../picker-skeleton';
import {
  addressedPeople,
  completeAddress,
  createAddressLookup,
  type TypedAddress,
} from './address-lookup';
import { assigneeSections } from './assignee-options';
import {
  createCompanySearchRows,
  createContactSearchRows,
} from './crm-search-rows';
import { createDatabaseRowSearchRows } from './database-row-search-rows';
import {
  createEntityCreationOffer,
  EntityCreationRow,
} from './EntityCreationRow';
import { createEntityHighlightIntent } from './entity-highlight-intent';
import {
  allowsEntityType,
  type CombinedEntity,
  canChooseBlockingTask,
  canChooseDependencyTask,
  canSuggestUser,
  createEntitySearchConfig,
  createRosterSearch,
  getEntitySearchText,
  getEntityTimestampedItem,
  getEntityType,
  getMaxLocalResults,
  isChannelEntity,
  quickAccessItemToEntity,
  sortEntitiesWithSelfFirst,
  threadMapper,
  useQuickAccessEntities,
  userToEntity,
  withServerContacts,
} from './entityUtils';
import {
  type AddressRow,
  AgentSectionRows,
  getEntityName,
  PropertyAddressRow,
  PropertyEntityRow,
} from './PropertyEntityRow';
import type { CreatedEntity, EntitySelectorConfig } from './types';

type EntityInputProps = {
  config: EntitySelectorConfig;
  selectedOptions: () => Set<string>;
  setSelectedOptions: (
    options: Set<string>,
    entityInfo?: { id: string; entity_type: EntityType; name: string }[]
  ) => void;
  /** UI-only selection metadata; never added to persisted entity references. */
  onUserSelected?: (user: IUser, custom: boolean) => void;
  onClose?: () => void;
  /** Escape in the search; `onClose` when absent, as a popover saves on close. */
  onCancel?: () => void;
  /** Standalone sheet spacing; leaves the popover presentation unchanged. */
  presentation?: 'sheet';
  /** Disable when the containing surface focuses the search on open. */
  autoFocus?: boolean;
  /** Override empty-result content; null hides the default message. */
  emptyState?: JSX.Element;
  /** A status mark after a row's name, such as a calendar guest's busy mark. */
  rowAccessory?: (entity: CombinedEntity) => JSX.Element;
  /** Takes pasted text before the search does, such as a list of addresses;
   * true when it used the text. */
  onPasteText?: (text: string) => boolean;
  /** Reports a row explicitly highlighted by pointer or keyboard, not the default row. */
  onHighlightedEntity?: (entity: CombinedEntity | undefined) => void;
};

const NO_ENTITIES_FOUND: Partial<Record<EntityType, () => string>> = {
  USER: () => t('taskProperties.noUsersFound'),
  DOCUMENT: () => t('taskProperties.noDocumentsFound'),
  CHANNEL: () => t('taskProperties.noChannelsFound'),
  PROJECT: () => t('taskProperties.noProjectsFound'),
  CHAT: () => t('taskProperties.noChatsFound'),
  COMPANY: () => t('taskProperties.noCompaniesFound'),
  CONTACT: () => t('taskProperties.noContactsFound'),
  THREAD: () => t('taskProperties.noEmailsFound'),
  TASK: () => t('taskProperties.noTasksFound'),
  INITIATIVE: () => t('taskProperties.noProjectsFound'),
  DATABASE_ROW: () => t('taskProperties.noDatabaseRowsFound'),
};

function noEntitiesFoundMessage(
  entityType: EntityType | EntityType[] | null | undefined
): string {
  const message =
    entityType && !Array.isArray(entityType)
      ? NO_ENTITIES_FOUND[entityType]
      : undefined;
  return message?.() ?? t('taskProperties.noEntitiesFound');
}

const MAX_LIST_HEIGHT = 192;
/** The people list's height when an Agents section follows it. */
const MAX_PEOPLE_HEIGHT = 144;

/** A section's heading in an Assignees list: People or Agents. */
function SectionHeading(props: { children: JSX.Element }) {
  return (
    <div class="shrink-0 px-2 pt-2 pb-1 text-xs font-medium text-ink-muted">
      {props.children}
    </div>
  );
}
const ROW_HEIGHT = 36;
const TOUCH_ROW_HEIGHT = 48;

const CARET_KEYS = new Set([
  'Home',
  'End',
  'ArrowLeft',
  'ArrowRight',
  'Backspace',
  'Delete',
]);

/**
 * Text and caret keys belong to the search field: a menu around the picker
 * would take a Space typed after letters for its typeahead and Home or End
 * for moving between its items.
 */
function typedInField(event: KeyboardEvent) {
  if (event.ctrlKey || event.metaKey) return false;
  return event.key.length === 1 || CARET_KEYS.has(event.key);
}

export function PropertyEntitySelector(props: EntityInputProps) {
  const [inputValue, setRawInputValue] = createSignal(
    props.config.initialSearch ?? ''
  );
  const [searchTerm, setSearchTerm] = createSignal(
    props.config.initialSearch?.toLowerCase() ?? ''
  );
  // Personal reads debounce themselves. Their UI must stop offering the old
  // query immediately, particularly when Enter selects a custom address.
  const search = () =>
    props.config.specificEntityType === 'USER'
      ? inputValue().toLowerCase()
      : searchTerm();
  const [selectedIndex, setSelectedIndex] = createSignal(0);
  const openedSelectedIds = [...props.selectedOptions()];
  const setInputValue = (value: string) => {
    // Typing replaces the highlighted result; the initial highlight is not preview intent.
    highlightIntent.clear();
    setSelectedIndex(0);
    setRawInputValue(value);
  };
  const keyboardMode = useKeyPressed(100);

  let scrollContainerRef: HTMLDivElement | undefined;
  let list: VirtualizerHandle | undefined;

  // Debounce search term updates (60ms like MentionsMenu)
  const debouncedSetSearchTerm = debounce(
    (term: string) => setSearchTerm(term.toLowerCase()),
    60
  );
  createEffect(() => debouncedSetSearchTerm(inputValue()));

  let searchInputRef!: HTMLInputElement;

  // Get self-filter context from config
  const selfFilterEntityType = () => props.config.selfFilter?.entityType;
  const selfFilterBlockId = () => props.config.selfFilter?.blockId;

  const augmentUserWithDmActivity = useAugmentUserWithDmActivity();

  // Get current user info for same-domain boost and self-boost in search
  const currentUserEmail = useEmail();
  const currentUserId = useUserId();
  const currentUserDomain = createMemo(() => {
    const email = currentUserEmail();
    return email ? email.split('@')[1] : undefined;
  });

  // Get items from quickAccess based on entity type
  const quickAccess = useQuickAccessEntities(
    () => props.config.specificEntityType,
    search,
    () =>
      props.config.specificEntityType !== 'THREAD' &&
      props.config.specificEntityType !== 'DATABASE_ROW' &&
      !(props.config.specificEntityType === 'USER' && props.config.users),
    () => props.config.excludedIds?.() ?? new Set<string>(),
    undefined,
    () => !!(props.config.requireTaskEdit || props.config.filterClosedTasks),
    () => (props.config.hideAutomatedAddresses ? 'recipient' : 'property')
  );
  const isQuickAccessLoading = quickAccess.isLoading;

  const contacts = createContactSearchRows(
    () => props.config.specificEntityType,
    search,
    (id) =>
      !!props.config.excludedIds?.().has(id) ||
      (props.config.selfFilter?.entityType === 'CONTACT' &&
        props.config.selfFilter.blockId === id)
  );
  const quickAccessItems = createMemo(() =>
    contacts.enabled()
      ? withServerContacts(
          quickAccess.items(),
          contacts.source.entities(),
          contacts.isExcluded
        )
      : quickAccess.items()
  );

  const companies = createCompanySearchRows(
    () => props.config.specificEntityType,
    search
  );

  const databaseRows = createDatabaseRowSearchRows(
    () => props.config.specificEntityType,
    search
  );

  // Fetch emails for browsing whenever threads are allowed: THREAD alone,
  // among several kinds, or any kind.
  const needsEmailSearch = () =>
    allowsEntityType(props.config.specificEntityType, 'THREAD');

  const emailsQuery = createEmailsInfiniteQuery(() => ({ view: 'all' }), {
    disabled: () => !needsEmailSearch(),
  });
  const emails = () => emailsQuery.data ?? [];

  // Server-side email search (query internally disables on blank text)
  const emailSearchQuery = useSearchSoupQuery(
    () => ({
      params: { page_size: 20 },
      body: {
        query: search(),
        match_type: 'partial' as const,
        include: ['emails' as const],
        search_on: 'name' as const,
      },
    }),
    () => ({
      enabled: needsEmailSearch(),
    })
  );

  // Server search results mapped to our format
  const serverEmails = createMemo((): CombinedEntity[] => {
    if (emailSearchQuery.status !== 'success' || !emailSearchQuery.data) {
      return [];
    }
    return emailSearchQuery.data
      .filter((entity) => entity.type === 'email')
      .map((entity) => threadMapper(entity as EmailEntity));
  });

  const emailSearchEnabled = () =>
    needsEmailSearch() && validateSearchServiceText(search().trim());
  const hasMore = () =>
    quickAccess.hasMore() ||
    (contacts.enabled() && contacts.source.hasMore()) ||
    (companies.enabled() && companies.source.hasMore()) ||
    (needsEmailSearch() &&
      (emailsQuery.hasNextPage ||
        (emailSearchEnabled() && emailSearchQuery.hasNextPage)));
  const isLoadingMore = () =>
    quickAccess.isLoadingMore() ||
    (contacts.enabled() && contacts.source.isLoadingMore()) ||
    (companies.enabled() && companies.source.isLoadingMore()) ||
    (needsEmailSearch() &&
      (emailsQuery.isFetchingNextPage || emailSearchQuery.isFetchingNextPage));
  const paginationError = () => {
    const quickAccessError = quickAccess.error();
    if (quickAccessError) return quickAccessError;
    const contactError = contacts.enabled()
      ? contacts.source.error()
      : undefined;
    if (contactError) return contactError;
    const companyError = companies.enabled()
      ? companies.source.error()
      : undefined;
    if (companyError) return companyError;
    const databaseRowError = databaseRows.enabled()
      ? databaseRows.source.error()
      : undefined;
    if (databaseRowError) return databaseRowError;
    if (!needsEmailSearch()) return undefined;
    if (emailsQuery.error) return emailsQuery.error;
    return emailSearchEnabled() ? emailSearchQuery.error : undefined;
  };
  const loadNextPages = async () => {
    const requests: Promise<unknown>[] = [];
    if (quickAccess.hasMore() && !quickAccess.isLoadingMore()) {
      requests.push(quickAccess.loadMore());
    }
    if (
      contacts.enabled() &&
      contacts.source.hasMore() &&
      !contacts.source.isLoadingMore()
    ) {
      requests.push(contacts.source.loadMore());
    }
    if (
      companies.enabled() &&
      companies.source.hasMore() &&
      !companies.source.isLoadingMore()
    ) {
      requests.push(companies.source.loadMore());
    }
    if (needsEmailSearch()) {
      if (emailsQuery.hasNextPage && !emailsQuery.isFetchingNextPage) {
        requests.push(emailsQuery.fetchNextPage());
      }
      if (
        emailSearchEnabled() &&
        emailSearchQuery.hasNextPage &&
        !emailSearchQuery.isFetchingNextPage
      ) {
        requests.push(emailSearchQuery.fetchNextPage());
      }
    }
    await Promise.all(requests);
  };

  // An explicit user pool replaces Quick Access options.
  const scopedUserEntities = createMemo(() => {
    if (props.config.specificEntityType !== 'USER' || !props.config.users) {
      return undefined;
    }
    return [
      ...props.config.users(),
      ...(props.config.additionalUsers?.() ?? []),
    ].map((user) => userToEntity(augmentUserWithDmActivity(user)));
  });

  const pinnedUsers = usePinnedContactUsers(
    props.selectedOptions,
    () =>
      allowsEntityType(props.config.specificEntityType, 'USER') &&
      !props.config.users
  );

  // Convert quickAccess items to CombinedEntity format.
  const entities = createMemo((): CombinedEntity[] => {
    const scoped = scopedUserEntities();
    if (scoped) return scoped;
    const specificEntityType = props.config.specificEntityType;

    // For THREAD type, use email data (not in quickAccess yet)
    if (specificEntityType === 'THREAD') {
      return emails().map(threadMapper);
    }

    // For DATABASE_ROW type, use server-backed row search directly.
    if (specificEntityType === 'DATABASE_ROW') {
      return databaseRows.entities();
    }

    // Convert quickAccess items to CombinedEntity
    const items = quickAccessItems();
    const additionalUsers = [
      ...new Map(
        [
          ...(specificEntityType === 'USER'
            ? (props.config.additionalUsers?.() ?? [])
            : []),
          ...pinnedUsers(),
        ].map((user) => [user.id, user])
      ).values(),
    ];
    const converted: CombinedEntity[] = additionalUsers.map(userToEntity);
    const additionalIds = new Set(additionalUsers.map((user) => user.id));

    for (const item of items) {
      if (additionalIds.has(item.id)) continue;
      // Augment users with DM activity
      if (item.kind === 'user') {
        const augmentedUser = augmentUserWithDmActivity(item.data);
        converted.push(userToEntity(augmentedUser));
      } else {
        const entity = quickAccessItemToEntity(item);
        const entityType = getEntityType(entity);
        const matches =
          !specificEntityType ||
          (Array.isArray(specificEntityType)
            ? entityType && specificEntityType.includes(entityType)
            : entityType === specificEntityType);
        if (entityType && matches) {
          converted.push(entity);
        }
      }
    }

    // Where threads are one of the allowed kinds, add the email browse list.
    if (allowsEntityType(specificEntityType, 'THREAD')) {
      const listed = new Set(converted.map((entity) => entity.id));
      converted.push(
        ...emails()
          .map(threadMapper)
          .filter((entity) => !listed.has(entity.id))
      );
    }

    return converted;
  });

  const customEmail = createMemo(() => {
    if (!props.config.allowCustomEmail) return undefined;
    const raw = inputValue()
      .trim()
      .replace(/^macro\|/i, '');
    if (!EmailValidator.validate(raw)) return undefined;
    const lower = raw.toLowerCase();
    const alreadyListed = entities().some(
      (entity) =>
        entity.kind === 'user' && entity.data.email.toLowerCase() === lower
    );
    if (alreadyListed) return undefined;
    return raw;
  });

  const customEmailEntity = (): CombinedEntity | undefined => {
    const email = customEmail();
    if (!email) return undefined;
    return userToEntity({ id: emailToId(email), email, name: email });
  };

  // Only a picker built for it looks addresses up.
  const typedAddress: Accessor<TypedAddress | undefined> = props.config
    .addressLookup
    ? createAddressLookup({
        enabled: () => true,
        text: inputValue,
        listed: (address) =>
          entities().some(
            (entity) =>
              entity.kind === 'user' &&
              entity.data.email.toLowerCase() === address
          ),
      })
    : () => undefined;

  const rosterSearch = createRosterSearch(currentUserDomain, currentUserId);
  const entitySearch = createFreshSearch<CombinedEntity>({
    config: createEntitySearchConfig(currentUserDomain, currentUserId),
    getName: getEntitySearchText,
    isChannelItem: isChannelEntity,
    getTimestamp: getEntityTimestampedItem,
  });

  const filteredEntities = createMemo(() => {
    const term = search();
    const excludedIds = props.config.excludedIds?.();
    const excludeEntity = props.config.excludeEntity;
    const offered = (entity: CombinedEntity) =>
      !excludedIds?.has(entity.id) && !excludeEntity?.(entity);
    const allEntities = entities().filter(offered);
    const userId = currentUserId();

    // Keep explicit rosters bounded; query-backed pages grow only on request.
    const maxLocalResults = getMaxLocalResults(
      props.config.specificEntityType === 'USER' && !!props.config.users,
      !!term,
      allEntities.length +
        serverEmails().length +
        companies.entities().length +
        databaseRows.entities().length
    );

    // Filter out the current entity when selecting same entity type
    const blockId = selfFilterBlockId();
    const currentEntityType = selfFilterEntityType();
    const excludeFilter = blockId
      ? (e: CombinedEntity) =>
          !(getEntityType(e) === currentEntityType && e.id === blockId)
      : () => true;

    // Dedicated database-row search already returns server-ranked matches.
    if (props.config.specificEntityType === 'DATABASE_ROW') {
      return allEntities.filter(excludeFilter);
    }

    const address = completeAddress(inputValue());
    if (
      address &&
      (props.config.allowCustomEmail || props.config.addressLookup)
    ) {
      // A complete address is an identity, not a display-name alias. It must
      // never redirect a calendar invitation to another person's mailbox, nor
      // assign someone else. Someone the picker doesn't list joins it once
      // their account is found.
      return addressedPeople(
        allEntities.filter(excludeFilter),
        address,
        typedAddress()
      );
    }

    if (props.config.specificEntityType === 'USER' && !props.config.users) {
      const eligible = allEntities.filter(excludeFilter);
      const byId = new Map(eligible.map((entity) => [entity.id, entity]));
      const page = quickAccessItems().flatMap((item) => {
        const entity = byId.get(item.id);
        return entity ? [entity] : [];
      });
      const pageIds = new Set(page.map((entity) => entity.id));
      const extras = eligible.filter((entity) => !pageIds.has(entity.id));
      // Selected/scoped extras remain independent; personal windows retain the
      // storage order and eligibility rather than being rescored or capped.
      return [
        ...page,
        ...(term ? entitySearch(extras, term).map(({ item }) => item) : extras),
      ];
    }

    const eligibleById = new Map(
      allEntities.filter(excludeFilter).map((entity) => [entity.id, entity])
    );
    const personal = quickAccessItems().flatMap((item) => {
      if (item.kind !== 'user' || item.personOrder === undefined) return [];
      const entity = eligibleById.get(item.id);
      return entity ? [entity] : [];
    });
    // Get visible entities based on search
    // Sort self to top BEFORE slicing to ensure self appears even if not in top 50 by default
    let localResults: CombinedEntity[];
    if (term && props.config.users) {
      localResults = capPeople(
        rankAgentsAfterPeople(
          rosterSearch(allEntities.filter(excludeFilter), term),
          (entity) => entity.id
        ),
        (entity) => entity.id,
        maxLocalResults
      );
    } else if (term) {
      localResults = entitySearch(allEntities, term)
        .slice(0, maxLocalResults)
        .map((result) => result.item)
        .filter(excludeFilter);
    } else {
      const ordered = sortEntitiesWithSelfFirst(
        allEntities.filter(excludeFilter),
        userId
      );
      localResults = props.config.users
        ? capPeople(
            ordered,
            (entity) => entity.id,
            maxLocalResults,
            props.config.outsideTeam
          )
        : ordered.slice(0, maxLocalResults);
    }

    // Server matches (email threads, companies, database rows) follow the local results.
    const serverMatches = term
      ? [
          ...(needsEmailSearch() ? serverEmails() : []),
          ...companies.entities(),
          ...databaseRows.entities(),
        ]
      : [];
    if (serverMatches.length > 0 || (needsEmailSearch() && term)) {
      const localIds = new Set(localResults.map((e) => e.id));
      const serverResults = serverMatches
        .filter(offered)
        .filter((e) => !localIds.has(e.id))
        .filter(excludeFilter);
      return preserveOrderedWindow(
        [...localResults, ...serverResults].slice(0, maxLocalResults),
        personal,
        (entity) => entity.id
      );
    }

    return preserveOrderedWindow(localResults, personal, (entity) => entity.id);
  });

  const isLoadingEntities = createMemo(() => {
    if (typedAddress()?.t === 'pending') return true;
    if (props.config.users) return false;
    if (props.config.specificEntityType === 'DATABASE_ROW') {
      return databaseRows.pending();
    }
    if (needsEmailSearch()) {
      return (
        emailsQuery.isLoading ||
        emailsQuery.isPending ||
        emailSearchQuery.isFetching ||
        contacts.pending() ||
        companies.pending() ||
        databaseRows.pending()
      );
    }
    return (
      isQuickAccessLoading() ||
      contacts.pending() ||
      companies.pending() ||
      databaseRows.pending()
    );
  });

  // Selected rows stay first without dropping retained, inaccessible references.
  const canChoose = (
    entity: CombinedEntity,
    selectedIds = props.selectedOptions(),
    query = inputValue()
  ) => {
    const selected = selectedIds.has(entity.id);
    if (
      props.config.requireTaskEdit &&
      !canChooseBlockingTask(entity, selected)
    )
      return false;
    if (
      props.config.filterClosedTasks &&
      !canChooseDependencyTask(entity, selected)
    )
      return false;
    return (
      !props.config.hideAutomatedAddresses ||
      canSuggestUser(entity, selected, query)
    );
  };
  const selectableEntities = createMemo(() => {
    const selectedIds = props.selectedOptions();
    const query = props.config.hideAutomatedAddresses ? inputValue() : '';
    return filteredEntities().filter((entity) =>
      canChoose(entity, selectedIds, query)
    );
  });
  // `useSelectedFirst` reads `allItems` only when search is empty, so this
  // pool never depends on typed search text.
  const selectablePool = createMemo(() => {
    const selectedIds = props.selectedOptions();
    return entities().filter((entity) => canChoose(entity, selectedIds, ''));
  });
  const sortedEntities = useSelectedFirst({
    items: selectableEntities,
    allItems: selectablePool,
    selectedIds: () => openedSelectedIds,
    searchQuery: search,
    getId: (e: CombinedEntity) => e.id,
  });

  // An Assignees picker with an Agents section lists its agents there, after
  // the people, whatever the people's order puts first.
  const agentSection = () => props.config.agents;
  const listRows = createMemo(() => {
    const section = agentSection();
    if (!section) return sortedEntities();
    // An agents-only menu lists no people, also when its search matches one.
    if (section.only) return [];
    return sortedEntities().filter((entity) => !isBotPrincipalId(entity.id));
  });
  const agentRows = createMemo(() =>
    agentSection()
      ? sortedEntities().filter((entity) => isBotPrincipalId(entity.id))
      : []
  );
  // Setting up an agent is offered while browsing, not as a search result.
  const createAgent = () => (search() ? undefined : agentSection()?.create?.());
  const showsPeopleHeading = () => !!agentSection() && listRows().length > 0;
  // With Agents after it, the people list is shorter in a popover, and in a
  // sheet a short one keeps its own height so Agents sits right below it.
  const peopleMaxHeight = () => {
    if (fills()) return undefined;
    return `${agentSection() ? MAX_PEOPLE_HEIGHT : MAX_LIST_HEIGHT}px`;
  };
  const peopleListFill = () => {
    if (!fills()) return undefined;
    return agentSection() ? 'min-h-0' : 'min-h-0 flex-1';
  };
  // Rows run: people, agents, Create an agent, the typed address, the create
  // offer.
  const agentStart = () => listRows().length;
  const createAgentIndex = () => agentStart() + agentRows().length;
  const addressIndex = () => createAgentIndex() + (createAgent() ? 1 : 0);
  const entityRows = createMemo(() => [...listRows(), ...agentRows()]);

  const toggleEntity = (entity: CombinedEntity, custom = false) => {
    const entityType = getEntityType(entity);
    if (!entityType || !canChoose(entity)) return;
    const newSelected = new Set(props.selectedOptions());
    const isCurrentlySelected = newSelected.has(entity.id);

    if (props.config.isMultiSelect) {
      if (isCurrentlySelected) {
        newSelected.delete(entity.id);
      } else {
        newSelected.add(entity.id);
      }
    } else {
      newSelected.clear();
      if (!isCurrentlySelected) newSelected.add(entity.id);
    }

    if (!isCurrentlySelected && entity.kind === 'user') {
      props.onUserSelected?.(
        {
          id: entity.data.id,
          email: entity.data.email,
          name: entity.data.name,
        },
        custom
      );
    }
    applySelection(newSelected, {
      id: entity.id,
      entity_type: entityType,
      name: getEntityName(entity),
    });
  };

  // A single pick closes the picker; a multiple one clears the search for
  // the next.
  function applySelection(selected: Set<string>, picked: CreatedEntity) {
    props.setSelectedOptions(selected, [picked]);
    if (!props.config.isMultiSelect && props.onClose) {
      props.onClose();
    } else if (props.config.isMultiSelect && searchInputRef) {
      setInputValue('');
      setSearchTerm('');
      setTimeout(() => searchInputRef.focus(), 0);
    }
  }

  // The row after the listed people for a typed address: a calendar guest
  // to add, or someone without a Macro account to invite instead.
  const addressRow = createMemo((): AddressRow | undefined => {
    const email = customEmail();
    if (email) {
      return {
        email,
        label: t('viewMenus.addAddress', { email }),
        checkbox: true,
        choose: () => {
          const entity = customEmailEntity();
          if (entity) toggleEntity(entity, true);
        },
      };
    }

    const typed = typedAddress();
    const invite = props.config.addressLookup?.invite;
    if (typed?.t !== 'no-account' || !invite) return undefined;
    return {
      email: typed.address,
      label: t('viewMenus.inviteAddress', { email: typed.address }),
      checkbox: false,
      // Leaves the picker as Escape does: a popover saves its picks, a
      // sheet drops them, since only Done applies a sheet's picks.
      choose: () => {
        (props.onCancel ?? props.onClose)?.();
        invite(typed.address);
      },
    };
  });
  const addressMessage = () => {
    const typed = typedAddress();
    if (typed?.t === 'failed') {
      return t('viewMenus.addressLookupFailed', { email: typed.address });
    }
    if (typed?.t === 'no-account') {
      return t('viewMenus.addressWithoutAccountDescription', {
        email: typed.address,
      });
    }
    return undefined;
  };

  const listedCount = () => addressIndex() + (addressRow() ? 1 : 0);
  const creation = createEntityCreationOffer({
    creation: () => props.config.creation,
    rowIndex: listedCount,
    setSelectedIndex,
    query: inputValue,
    // Settled once the search has answered; cache refreshes of an answered
    // search keep the offer, so Enter's row never shifts under the user.
    settled: () =>
      search() === inputValue().toLowerCase() &&
      !quickAccess.isSearching() &&
      !contacts.pending() &&
      !companies.pending() &&
      !databaseRows.pending(),
    listedNames: () => entities().map(getEntityName),
    onCreated: (created) => {
      const selected = props.config.isMultiSelect
        ? new Set(props.selectedOptions())
        : new Set<string>();
      applySelection(selected.add(created.id), created);
    },
    onOpenComposer: () => props.onClose?.(),
  });

  const resultCount = () => listedCount() + (creation.offer() ? 1 : 0);

  // Hold the row the user moved to by identity while pages are added around
  // it; a new search releases it.
  const highlight = createSelectionAnchor({
    items: entityRows,
    key: (entity) => entity.id,
    scope: search,
    selectedIndex,
    setSelectedIndex,
  });
  const highlightIntent = createEntityHighlightIntent({
    entities: sortedEntities,
    onHighlightedEntity: () => props.onHighlightedEntity,
  });
  // A new search moves the highlight and the list to the top; a further page
  // listed below keeps both where the user put them.
  createEffect(
    on(
      search,
      () => {
        setSelectedIndex(0);
        highlightIntent.clear();
        creation.hold(false);
        if (scrollContainerRef) scrollContainerRef.scrollTop = 0;
      },
      { defer: true }
    )
  );
  let previousWindow: string | undefined;
  createEffect(
    on(quickAccess.windowKey, (key) => {
      if (!key) return;
      if (previousWindow && key !== previousWindow) {
        highlightIntent.clear();
        setSelectedIndex(0);
        if (scrollContainerRef) scrollContainerRef.scrollTop = 0;
      }
      previousWindow = key;
    })
  );
  const loadNext = () => fireAndForget(loadNextPages(), 'property-picker');
  // Read each failed source again: a failed later email page is the next one
  // still to fetch, and a failed first page is read from the start.
  const retryEmailPages = (query: {
    data?: unknown[];
    error: unknown;
    fetchNextPage: () => Promise<unknown>;
    refetch: () => Promise<unknown>;
  }) => {
    if (!query.error) return undefined;
    return query.data?.length ? query.fetchNextPage() : query.refetch();
  };
  const retryPages = () =>
    fireAndForget(
      Promise.all([
        quickAccess.error() ? quickAccess.retry() : undefined,
        contacts.enabled() && contacts.source.error()
          ? contacts.source.retry()
          : undefined,
        companies.enabled() && companies.source.error()
          ? companies.source.retry()
          : undefined,
        databaseRows.enabled() && databaseRows.source.error()
          ? databaseRows.source.retry()
          : undefined,
        needsEmailSearch() ? retryEmailPages(emailsQuery) : undefined,
        emailSearchEnabled() ? retryEmailPages(emailSearchQuery) : undefined,
      ]),
      'property-picker'
    );
  // Further pages load as the end of the list scrolls into view. With no rows
  // listed, the sentinel sits below the empty list and keeps reading pages
  // until one matches or the sources end. A failed page waits for Retry. The
  // sentinel opts out of scroll anchoring: as the anchor, it would be held in
  // view while each page lands above it, and every page would load the next.
  const [sentinel, setSentinel] = createSignal<HTMLDivElement>();
  useInfiniteScrollSentinel({
    sentinel,
    hasNextPage: () => hasMore() && !paginationError(),
    isFetchingNextPage: isLoadingMore,
    fetchNextPage: loadNext,
  });

  // Scroll the selected row into view during keyboard navigation; agent rows
  // scroll themselves.
  createEffect(() => {
    const index = selectedIndex();
    if (keyboardMode() && index < listRows().length)
      list?.scrollToIndex(index, { align: 'nearest' });
  });

  // Leaves the picker as Escape does: a popover saves its picks, a sheet
  // drops them.
  const leave = () => (props.onCancel ?? props.onClose)?.();
  const chooseCreateAgent = () => {
    const create = createAgent();
    if (!create) return;
    leave();
    create.open();
  };

  // An Assignees menu opened from the agent pill starts at the first agent. A
  // sheet shows its Agents section without a highlight, which would read as
  // a pick under a finger.
  let startedAtAgents = false;
  createEffect(() => {
    if (startedAtAgents || !agentSection()?.startAtAgents) return;
    if (props.config.fillHeight) return;
    if (agentRows().length > 0) {
      startedAtAgents = true;
      setSelectedIndex(agentStart());
      highlight.hold();
    } else if (createAgent()) {
      startedAtAgents = true;
      setSelectedIndex(createAgentIndex());
    }
  });

  const chooseRow = (index: number) => {
    if (index < entityRows().length) {
      const entity = entityRows()[index];
      if (entity) toggleEntity(entity);
    } else if (index < addressIndex()) {
      chooseCreateAgent();
    } else if (index < listedCount()) {
      addressRow()?.choose();
    } else {
      fireAndForget(creation.choose(), 'property-picker');
    }
  };

  const handleKeyDown = (e: KeyboardEvent) => {
    if (e.defaultPrevented || e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      (props.onCancel ?? props.onClose)?.();
      return;
    }
    if (e.key === 'PageDown' && hasMore()) {
      e.preventDefault();
      e.stopPropagation();
      if (!isLoadingMore()) loadNext();
      return;
    }
    if (typedInField(e)) e.stopPropagation();
    const total = resultCount();
    if (total === 0) return;

    if (e.key === 'ArrowDown' || (e.ctrlKey && e.key === 'j')) {
      e.preventDefault();
      setSelectedIndex((prev) => (Math.min(prev, total - 1) + 1) % total);
      highlight.hold();
      highlightIntent.keyboard(entityRows()[selectedIndex()]?.id);
    } else if (e.key === 'ArrowUp' || (e.ctrlKey && e.key === 'k')) {
      e.preventDefault();
      setSelectedIndex(
        (prev) => (Math.min(prev, total - 1) - 1 + total) % total
      );
      highlight.hold();
      highlightIntent.keyboard(entityRows()[selectedIndex()]?.id);
    } else if (
      e.key === 'Enter' ||
      // A comma after a typed address adds it, as in an address field.
      (e.key === ',' &&
        props.config.allowCustomEmail &&
        completeAddress(inputValue()))
    ) {
      e.preventDefault();
      chooseRow(Math.min(selectedIndex(), total - 1));
    }
    creation.hold(selectedIndex() === listedCount());
    if (e.defaultPrevented) e.stopPropagation();
  };

  useSearchInputFocus(
    () => searchInputRef,
    () => props.autoFocus !== false
  );

  const fills = () => props.config.fillHeight === true;
  const inSheet = () => props.presentation === 'sheet';
  const keepSearchFocus = (event: Event) => event.preventDefault();
  // Outside a sheet the field is a combobox over a listbox of the rows; a
  // sheet's rows are checkboxes the person taps.
  const listId = createUniqueId();
  const optionId = (index: number) =>
    inSheet() ? undefined : `${listId}-option-${index}`;
  const multiselectable = () =>
    !inSheet() && props.config.isMultiSelect ? true : undefined;
  const activeOption = () => {
    const total = resultCount();
    if (total === 0) return undefined;
    return optionId(Math.min(selectedIndex(), total - 1));
  };

  const selectedEntityCountAtOpen = createMemo(() => {
    if (!props.config.isMultiSelect || searchTerm()) return 0;

    return listRows().filter((entity) => openedSelectedIds.includes(entity.id))
      .length;
  });
  const shouldShowSelectedDivider = (index: number) => {
    const selectedCount = selectedEntityCountAtOpen();
    if (selectedCount === 0) return false;
    if (selectedCount === listRows().length) return false;

    return index === selectedCount;
  };
  const sections = createMemo(() => {
    const isOutside = props.config.outsideTeam;
    if (!isOutside || search()) return { outside: -1, agents: -1 };
    return assigneeSections(
      listRows().map((entity) => entity.id),
      selectedEntityCountAtOpen(),
      isOutside
    );
  });

  return (
    <div class={cn(fills() && 'flex min-h-0 flex-1 flex-col')}>
      <div class="relative shrink-0">
        <div
          class={cn(
            'flex w-full items-center gap-2',
            inSheet() ? 'px-4 pb-4' : 'py-2 px-2 border-b border-edge-divider'
          )}
        >
          <Show when={!inSheet()}>
            <SearchIcon class="size-4 text-ink-muted" />
          </Show>
          <input
            class={
              inSheet()
                ? inputClasses({ class: 'min-h-11' })
                : 'w-full caret-accent'
            }
            aria-label={props.config.placeholder}
            ref={searchInputRef}
            type="text"
            role={inSheet() ? undefined : 'combobox'}
            aria-autocomplete={inSheet() ? undefined : 'list'}
            aria-expanded={inSheet() ? undefined : resultCount() > 0}
            aria-controls={!inSheet() && resultCount() > 0 ? listId : undefined}
            aria-activedescendant={activeOption()}
            value={inputValue()}
            onInput={(e) => setInputValue(e.currentTarget.value)}
            onPaste={(e) => {
              const text = e.clipboardData?.getData('text') ?? '';
              if (!props.onPasteText?.(text)) return;
              e.preventDefault();
              setInputValue('');
            }}
            // Handle picker navigation before the enclosing dropdown consumes it.
            onKeyDown={handleKeyDown}
            placeholder={props.config.placeholder}
          />
        </div>
      </div>
      <Show when={listedCount() > 0}>
        {/* Picking a row keeps focus in the search field: a tap that moved
          it would drop the phone keyboard until the refocus below. iOS
          devices still send mousedown after a cancelled pointerdown. */}
        <div
          id={listId}
          role={inSheet() ? undefined : 'listbox'}
          aria-label={inSheet() ? undefined : props.config.placeholder}
          aria-multiselectable={multiselectable()}
          // The create row renders below the list's other surfaces.
          aria-owns={creation.offer() ? optionId(listedCount()) : undefined}
          class={cn(
            inSheet() ? 'px-4' : 'p-1.5',
            fills() && 'flex min-h-0 flex-1 flex-col'
          )}
          onPointerDown={keepSearchFocus}
          onMouseDown={keepSearchFocus}
        >
          <Show when={showsPeopleHeading()}>
            <SectionHeading>{t('agentAssignee.people')}</SectionHeading>
          </Show>
          <Show when={listRows().length > 0}>
            <div
              ref={scrollContainerRef}
              style={{ 'max-height': peopleMaxHeight() }}
              onMouseOut={(event) => {
                const row = (event.target as Element).closest(
                  '[data-entity-index]'
                );
                if (!row || !event.currentTarget.contains(row)) return;
                if (
                  event.relatedTarget instanceof Node &&
                  row.contains(event.relatedTarget)
                )
                  return;
                highlightIntent.pointerLeave(
                  listRows()[Number(row.getAttribute('data-entity-index'))]?.id
                );
              }}
              class={cn(
                'overflow-y-auto overflow-x-hidden touch:overscroll-none scrollbar-hidden',
                peopleListFill()
              )}
            >
              <Virtualizer
                ref={(handle) => {
                  list = handle;
                }}
                data={listRows()}
                itemSize={isTouchDevice() ? TOUCH_ROW_HEIGHT : ROW_HEIGHT}
              >
                {(entity, index) => (
                  <PropertyEntityRow
                    entity={entity}
                    index={index()}
                    optionId={optionId(index())}
                    selected={props.selectedOptions().has(entity.id)}
                    highlighted={index() === selectedIndex()}
                    keyboardMode={keyboardMode()}
                    divider={
                      (!inSheet() && shouldShowSelectedDivider(index())) ||
                      sections().agents === index()
                    }
                    heading={
                      sections().outside === index()
                        ? t('viewMenus.outsideYourTeam')
                        : undefined
                    }
                    multiselect={props.config.isMultiSelect}
                    visibleCheckboxes={props.config.visibleCheckboxes}
                    inSheet={inSheet()}
                    accessory={props.rowAccessory?.(entity)}
                    dependencyTask={
                      (props.config.filterClosedTasks ||
                        props.config.requireTaskEdit) &&
                      entity.kind === 'entity' &&
                      entity.data.type === 'document' &&
                      entity.data.subType?.type === 'task'
                    }
                    onToggle={() => toggleEntity(entity)}
                    onMouseEnter={() => {
                      if (!keyboardMode()) {
                        setSelectedIndex(index());
                        highlight.hold();
                        creation.hold(false);
                        highlightIntent.pointer(entity.id);
                      }
                    }}
                  />
                )}
              </Virtualizer>
              <Show when={hasMore()}>
                <div ref={setSentinel} class="h-px [overflow-anchor:none]" />
              </Show>
            </div>
          </Show>
          <Show when={agentSection()}>
            {(section) => (
              <AgentSectionRows
                rows={agentRows()}
                optionId={optionId}
                start={agentStart()}
                separated={listRows().length > 0}
                fills={fills()}
                hint={section().hint}
                selected={(id) => props.selectedOptions().has(id)}
                highlighted={selectedIndex()}
                keyboardMode={keyboardMode()}
                multiselect={props.config.isMultiSelect}
                visibleCheckboxes={props.config.visibleCheckboxes}
                inSheet={inSheet()}
                create={createAgent()}
                createIndex={createAgentIndex()}
                onToggle={toggleEntity}
                onHover={(index) => {
                  if (keyboardMode()) return;
                  setSelectedIndex(index);
                  if (index < entityRows().length) highlight.hold();
                  else highlight.release();
                  creation.hold(false);
                }}
                onCreate={chooseCreateAgent}
              />
            )}
          </Show>
          <Show when={addressRow()}>
            {(row) => (
              <PropertyAddressRow
                row={row()}
                optionId={optionId(addressIndex())}
                multiselect={props.config.isMultiSelect}
                visibleCheckboxes={props.config.visibleCheckboxes}
                highlighted={addressIndex() === selectedIndex()}
                onMouseEnter={() => {
                  highlightIntent.clear();
                  if (!keyboardMode()) setSelectedIndex(addressIndex());
                }}
              />
            )}
          </Show>
        </div>
      </Show>

      <Show when={paginationError()}>
        <div role="status" class="px-2 py-2 text-xs text-ink-muted">
          {t('common.optionsUnavailable')}
        </div>
      </Show>
      <Show when={listedCount() === 0 && !paginationError()}>
        {props.emptyState !== undefined ? (
          props.emptyState
        ) : (
          <Show
            when={!isLoadingEntities() && !hasMore()}
            fallback={<PickerRowsSkeleton label={t('common.loadingOptions')} />}
          >
            <div class="text-center py-4 text-ink-muted text-sm">
              {addressMessage() ??
                props.config.emptyMessage ??
                noEntitiesFoundMessage(props.config.specificEntityType)}
            </div>
          </Show>
        )}
      </Show>
      <Show when={sortedEntities().length === 0 && hasMore()}>
        <div ref={setSentinel} class="h-px [overflow-anchor:none]" />
      </Show>
      <Show when={isLoadingMore()}>
        <PickerRowsSkeleton label={t('common.loadingOptions')} count={2} />
      </Show>
      <Show when={paginationError()}>
        <Button
          variant="ghost"
          class="w-full"
          disabled={isLoadingMore()}
          onPointerDown={(event) => event.preventDefault()}
          onClick={retryPages}
        >
          {t('viewMenus.retryOptions')}
        </Button>
      </Show>
      <Show when={creation.offer()}>
        <EntityCreationRow
          label={creation.label()}
          optionId={optionId(listedCount())}
          listbox={
            !inSheet() && listedCount() === 0
              ? {
                  id: listId,
                  label: props.config.placeholder,
                  multiselectable: multiselectable(),
                }
              : undefined
          }
          multiselect={props.config.isMultiSelect}
          pending={creation.pending()}
          highlighted={listedCount() === selectedIndex()}
          inSheet={inSheet()}
          onChoose={() => fireAndForget(creation.choose(), 'property-picker')}
          onMouseEnter={() => {
            if (keyboardMode()) return;
            highlightIntent.clear();
            setSelectedIndex(listedCount());
            highlight.release();
            creation.hold(true);
          }}
        />
      </Show>
    </div>
  );
}
