import { useCrmCompanySearchSource } from '@app/features/crm/crm-search';
import { useCrmContactMentionSource } from '@app/features/crm/record-adapter';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { useInfiniteScrollSentinel } from '@app/lib/primitives/infinite-scroll-sentinel';
import { UserIcon } from '@core/component/UserIcon';
import { disableCrmContactSearch } from '@core/constant/featureFlags';
import { keepUnchangedRows } from '@core/context/quickAccess/unchanged-rows';
import { useEmail, useUserId } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { emailToId, useAugmentUserWithDmActivity } from '@core/user';
import {
  capPeople,
  rankAgentsAfterPeople,
} from '@core/user/people-before-agents';
import type { IUser } from '@core/user/types';
import { debouncedDependent } from '@core/util/debounce';
import { fireAndForget } from '@core/util/fireAndForget';
import { createFreshSearch } from '@core/util/freshSort';
import { preserveOrderedWindow } from '@core/util/ordered-window';
import { createSelectionAnchor } from '@core/util/selection-anchor';
import { matchesTokenSubsequences } from '@core/util/string';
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
  type JSX,
  on,
  Show,
} from 'solid-js';
import { Virtualizer, type VirtualizerHandle } from 'virtua/solid';
import {
  addressedPeople,
  completeAddress,
  createAddressLookup,
  type TypedAddress,
} from './address-lookup';
import {
  createEntityCreationOffer,
  EntityCreationRow,
} from './EntityCreationRow';
import {
  allowsEntityType,
  type CombinedEntity,
  canChooseBlockingTask,
  createEntitySearchConfig,
  createRosterSearch,
  getEntitySearchText,
  getEntityTimestampedItem,
  getEntityType,
  getEntityTypePluralLabel,
  getMaxLocalResults,
  isChannelEntity,
  quickAccessItemToEntity,
  sortEntitiesWithSelfFirst,
  threadMapper,
  useQuickAccessEntities,
  userToEntity,
  withServerContacts,
} from './entityUtils';
import { OptionCheckBox } from './OptionCheckBox';
import { getEntityName, PropertyEntityRow } from './PropertyEntityRow';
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
  /** Override empty-result content; null hides the default message. */
  emptyState?: JSX.Element;
  /** Reports a row explicitly highlighted by pointer or keyboard, not the default row. */
  onHighlightedEntity?: (entity: CombinedEntity | undefined) => void;
};

type AddressRow = {
  email: string;
  label: string;
  /** A multiselect picker checks it, as it would a listed person. */
  checkbox: boolean;
  choose: () => void;
};

const MAX_LIST_HEIGHT = 192;
const ROW_HEIGHT = 36;
const TOUCH_ROW_HEIGHT = 48;
const SERVER_SEARCH_DEBOUNCE_MS = 250;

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
  const [intentEntityId, setIntentEntityId] = createSignal<string>();
  let pointerIntentEntityId: string | undefined;
  const openedSelectedIds = [...props.selectedOptions()];
  const setInputValue = (value: string) => {
    // Typing replaces the highlighted result; the initial highlight is not preview intent.
    pointerIntentEntityId = undefined;
    setIntentEntityId(undefined);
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
      !(props.config.specificEntityType === 'USER' && props.config.users),
    () => props.config.excludedIds?.() ?? new Set<string>(),
    undefined,
    () => !!props.config.requireTaskEdit
  );
  const isQuickAccessLoading = quickAccess.isLoading;

  // Quick Access holds recent and cached contacts only. A typed search also
  // reads the server's CRM contact search, as Cmd+K and @ mentions do, so any
  // contact Customers > People finds is found here too.
  const contactSearchDisabled = useFeatureFlag(disableCrmContactSearch);
  const typedContactSearch = () =>
    allowsEntityType(props.config.specificEntityType, 'CONTACT') &&
    !contactSearchDisabled().enabled
      ? search().trim()
      : '';
  const contactSearch = debouncedDependent(
    typedContactSearch,
    SERVER_SEARCH_DEBOUNCE_MS
  );
  const contactSearchEnabled = () =>
    typedContactSearch().length > 0 && contactSearch().length > 0;
  const serverContacts = useCrmContactMentionSource(
    contactSearch,
    contactSearchEnabled,
    () => false
  );
  const contactSearchPending = () =>
    typedContactSearch().length > 0 &&
    (typedContactSearch() !== contactSearch() || serverContacts.isLoading());
  const isExcludedContact = (id: string) =>
    !!props.config.excludedIds?.().has(id) ||
    (props.config.selfFilter?.entityType === 'CONTACT' &&
      props.config.selfFilter.blockId === id);
  const quickAccessItems = createMemo(() =>
    contactSearchEnabled()
      ? withServerContacts(
          quickAccess.items(),
          serverContacts.entities(),
          isExcludedContact
        )
      : quickAccess.items()
  );

  // Quick Access holds the 500 most recent companies. A typed search also
  // reads the search service's company name and domain match, where Cmd+K's
  // company results come from, so any company Customers lists is found here.
  const typedCompanySearch = () =>
    allowsEntityType(props.config.specificEntityType, 'COMPANY')
      ? search().trim()
      : '';
  const companySearch = debouncedDependent(
    typedCompanySearch,
    SERVER_SEARCH_DEBOUNCE_MS
  );
  const typedCompanySearchValid = () =>
    typedCompanySearch().length > 0 &&
    validateSearchServiceText(typedCompanySearch());
  const companySearchEnabled = () =>
    typedCompanySearchValid() && validateSearchServiceText(companySearch());
  const serverCompanies = useCrmCompanySearchSource(
    companySearch,
    companySearchEnabled
  );
  const companySearchPending = () =>
    typedCompanySearchValid() &&
    (typedCompanySearch() !== companySearch() || serverCompanies.isLoading());
  // Rows answering an earlier search stay only while they still match. A row
  // keeps its object while its company is unchanged, so a further page does
  // not remount the rows already listed.
  const serverCompanyEntities = createMemo((previous: CombinedEntity[]) => {
    if (!companySearchEnabled()) return [];
    const term = typedCompanySearch();
    const settled = companySearch() === term;
    const rows = serverCompanies
      .companies()
      .map(
        (company): CombinedEntity => ({
          kind: 'entity',
          id: company.id,
          data: company,
        })
      )
      .filter(
        (entity) =>
          settled || matchesTokenSubsequences(getEntitySearchText(entity), term)
      );
    return keepUnchangedRows(previous, rows);
  }, []);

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
    (contactSearchEnabled() && serverContacts.hasMore()) ||
    (companySearchEnabled() && serverCompanies.hasMore()) ||
    (needsEmailSearch() &&
      (emailsQuery.hasNextPage ||
        (emailSearchEnabled() && emailSearchQuery.hasNextPage)));
  const isLoadingMore = () =>
    quickAccess.isLoadingMore() ||
    (contactSearchEnabled() && serverContacts.isLoadingMore()) ||
    (companySearchEnabled() && serverCompanies.isLoadingMore()) ||
    (needsEmailSearch() &&
      (emailsQuery.isFetchingNextPage || emailSearchQuery.isFetchingNextPage));
  const paginationError = () => {
    const quickAccessError = quickAccess.error();
    if (quickAccessError) return quickAccessError;
    const contactError = contactSearchEnabled()
      ? serverContacts.error()
      : undefined;
    if (contactError) return contactError;
    const companyError = companySearchEnabled()
      ? serverCompanies.error()
      : undefined;
    if (companyError) return companyError;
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
      contactSearchEnabled() &&
      serverContacts.hasMore() &&
      !serverContacts.isLoadingMore()
    ) {
      requests.push(serverContacts.loadMore());
    }
    if (
      companySearchEnabled() &&
      serverCompanies.hasMore() &&
      !serverCompanies.isLoadingMore()
    ) {
      requests.push(serverCompanies.loadMore());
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
    const raw = inputValue().trim();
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
    const allEntities = entities().filter(
      (entity) => !excludedIds?.has(entity.id)
    );
    const userId = currentUserId();

    // Keep explicit rosters bounded; query-backed pages grow only on request.
    const maxLocalResults = getMaxLocalResults(
      props.config.specificEntityType === 'USER' && !!props.config.users,
      !!term,
      allEntities.length +
        serverEmails().length +
        serverCompanyEntities().length
    );

    // Filter out the current entity when selecting same entity type
    const blockId = selfFilterBlockId();
    const currentEntityType = selfFilterEntityType();
    const excludeFilter = blockId
      ? (e: CombinedEntity) =>
          !(getEntityType(e) === currentEntityType && e.id === blockId)
      : () => true;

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
        ? capPeople(ordered, (entity) => entity.id, maxLocalResults)
        : ordered.slice(0, maxLocalResults);
    }

    // Server matches (email threads, companies) follow the local results.
    const serverMatches = term
      ? [
          ...(needsEmailSearch() ? serverEmails() : []),
          ...serverCompanyEntities(),
        ]
      : [];
    if (serverMatches.length > 0 || (needsEmailSearch() && term)) {
      const localIds = new Set(localResults.map((e) => e.id));
      const serverResults = serverMatches
        .filter((entity) => !excludedIds?.has(entity.id))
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
    if (needsEmailSearch()) {
      return (
        emailsQuery.isLoading ||
        emailsQuery.isPending ||
        emailSearchQuery.isFetching ||
        contactSearchPending() ||
        companySearchPending()
      );
    }
    return (
      isQuickAccessLoading() || contactSearchPending() || companySearchPending()
    );
  });

  // Selected rows stay first without dropping retained, inaccessible references.
  const selectableEntities = createMemo(() =>
    props.config.requireTaskEdit
      ? filteredEntities().filter((entity) =>
          canChooseBlockingTask(entity, props.selectedOptions().has(entity.id))
        )
      : filteredEntities()
  );
  const selectablePool = createMemo(() =>
    props.config.requireTaskEdit
      ? entities().filter((entity) =>
          canChooseBlockingTask(entity, props.selectedOptions().has(entity.id))
        )
      : entities()
  );
  const sortedEntities = useSelectedFirst({
    items: selectableEntities,
    allItems: selectablePool,
    selectedIds: () => openedSelectedIds,
    searchQuery: search,
    getId: (e: CombinedEntity) => e.id,
  });

  const toggleEntity = (entity: CombinedEntity, custom = false) => {
    const entityType = getEntityType(entity);
    if (
      !entityType ||
      (props.config.requireTaskEdit &&
        !canChooseBlockingTask(entity, props.selectedOptions().has(entity.id)))
    )
      return;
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

  const listedCount = () => sortedEntities().length + (addressRow() ? 1 : 0);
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
      !contactSearchPending() &&
      !companySearchPending(),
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
    items: sortedEntities,
    key: (entity) => entity.id,
    scope: search,
    selectedIndex,
    setSelectedIndex,
  });
  createEffect(() => {
    if (!props.onHighlightedEntity) return;
    const id = intentEntityId();
    props.onHighlightedEntity(
      sortedEntities().find((entity) => entity.id === id)
    );
  });
  // A new search moves the highlight and the list to the top; a further page
  // listed below keeps both where the user put them.
  createEffect(
    on(
      search,
      () => {
        setSelectedIndex(0);
        pointerIntentEntityId = undefined;
        setIntentEntityId(undefined);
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
        pointerIntentEntityId = undefined;
        setIntentEntityId(undefined);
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
        contactSearchEnabled() && serverContacts.error()
          ? serverContacts.retry()
          : undefined,
        companySearchEnabled() && serverCompanies.error()
          ? serverCompanies.retry()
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

  // Scroll the selected row into view during keyboard navigation
  createEffect(() => {
    const index = selectedIndex();
    if (keyboardMode()) list?.scrollToIndex(index, { align: 'nearest' });
  });

  // Rows run: listed entities, the typed address, the create offer.
  const chooseRow = (index: number) => {
    if (index < sortedEntities().length) {
      const entity = sortedEntities()[index];
      if (entity) toggleEntity(entity);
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
    const total = resultCount();
    if (total === 0) return;

    if (e.key === 'ArrowDown' || (e.ctrlKey && e.key === 'j')) {
      e.preventDefault();
      setSelectedIndex((prev) => (Math.min(prev, total - 1) + 1) % total);
      highlight.hold();
      pointerIntentEntityId = undefined;
      setIntentEntityId(sortedEntities()[selectedIndex()]?.id);
    } else if (e.key === 'ArrowUp' || (e.ctrlKey && e.key === 'k')) {
      e.preventDefault();
      setSelectedIndex(
        (prev) => (Math.min(prev, total - 1) - 1 + total) % total
      );
      highlight.hold();
      pointerIntentEntityId = undefined;
      setIntentEntityId(sortedEntities()[selectedIndex()]?.id);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      chooseRow(Math.min(selectedIndex(), total - 1));
    }
    creation.hold(selectedIndex() === listedCount());
    if (e.defaultPrevented) e.stopPropagation();
  };

  useSearchInputFocus(() => searchInputRef);

  const fills = () => props.config.fillHeight === true;
  const inSheet = () => props.presentation === 'sheet';
  const keepSearchFocus = (event: Event) => event.preventDefault();

  const selectedEntityCountAtOpen = createMemo(() => {
    if (!props.config.isMultiSelect || searchTerm()) return 0;

    return sortedEntities().filter((entity) =>
      openedSelectedIds.includes(entity.id)
    ).length;
  });
  const shouldShowSelectedDivider = (index: number) => {
    const selectedCount = selectedEntityCountAtOpen();
    if (selectedCount === 0) return false;
    if (selectedCount === sortedEntities().length) return false;

    return index === selectedCount;
  };

  return (
    <div class={cn(fills() && 'flex min-h-0 flex-1 flex-col')}>
      <div class="relative shrink-0">
        <div
          class={cn(
            'flex w-full items-center gap-2',
            inSheet() ? 'px-4 pb-4' : 'py-2 px-2 border-b border-edge-muted'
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
            value={inputValue()}
            onInput={(e) => setInputValue(e.currentTarget.value)}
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
          class={cn(
            inSheet() ? 'px-4' : 'p-1.5',
            fills() && 'flex min-h-0 flex-1 flex-col'
          )}
          onPointerDown={keepSearchFocus}
          onMouseDown={keepSearchFocus}
        >
          <Show when={sortedEntities().length > 0}>
            <div
              ref={scrollContainerRef}
              style={{
                'max-height': fills() ? undefined : `${MAX_LIST_HEIGHT}px`,
              }}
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
                if (
                  pointerIntentEntityId !==
                  sortedEntities()[
                    Number(row.getAttribute('data-entity-index'))
                  ]?.id
                )
                  return;
                pointerIntentEntityId = undefined;
                setIntentEntityId(undefined);
              }}
              class={cn(
                'overflow-y-auto overflow-x-hidden touch:overscroll-none scrollbar-hidden',
                fills() && 'min-h-0 flex-1'
              )}
            >
              <Virtualizer
                ref={(handle) => {
                  list = handle;
                }}
                data={sortedEntities()}
                itemSize={isTouchDevice() ? TOUCH_ROW_HEIGHT : ROW_HEIGHT}
              >
                {(entity, index) => (
                  <PropertyEntityRow
                    entity={entity}
                    index={index()}
                    selected={props.selectedOptions().has(entity.id)}
                    highlighted={index() === selectedIndex()}
                    keyboardMode={keyboardMode()}
                    divider={!inSheet() && shouldShowSelectedDivider(index())}
                    multiselect={props.config.isMultiSelect}
                    visibleCheckboxes={props.config.visibleCheckboxes}
                    inSheet={inSheet()}
                    onToggle={() => toggleEntity(entity)}
                    onMouseEnter={() => {
                      if (!keyboardMode()) {
                        setSelectedIndex(index());
                        highlight.hold();
                        creation.hold(false);
                        pointerIntentEntityId = entity.id;
                        setIntentEntityId(entity.id);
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
          <Show when={addressRow()}>
            {(row) => {
              const rowIndex = () => sortedEntities().length;
              return (
                <div
                  class="group rounded-lg w-full flex items-center justify-between gap-1.5 p-1.5 px-2 text-left text-ink font-normal cursor-default min-w-0 touch:min-h-12"
                  classList={{
                    'bg-hover': rowIndex() === selectedIndex(),
                  }}
                  onClick={() => row().choose()}
                  onMouseEnter={() => {
                    pointerIntentEntityId = undefined;
                    setIntentEntityId(undefined);
                    if (!keyboardMode()) setSelectedIndex(rowIndex());
                  }}
                >
                  <Show when={props.config.isMultiSelect && row().checkbox}>
                    <div class="shrink-0">
                      <OptionCheckBox checked={false} multiselect />
                    </div>
                  </Show>
                  <div class="flex items-center gap-2 flex-1 min-w-0">
                    <div class="size-4 shrink-0 flex items-center">
                      <UserIcon
                        id={emailToId(row().email)}
                        name={row().email}
                        size="sm"
                        isDeleted={false}
                        suppressClick={true}
                      />
                    </div>
                    <span class="truncate min-w-0">{row().label}</span>
                  </div>
                </div>
              );
            }}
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
          <div class="text-center py-4 text-ink-muted text-sm">
            <Show
              when={!isLoadingEntities() && !hasMore()}
              fallback={<span>Loading...</span>}
            >
              {addressMessage() ??
                props.config.emptyMessage ??
                `No ${getEntityTypePluralLabel(props.config.specificEntityType)} found`}
            </Show>
          </div>
        )}
      </Show>
      <Show when={sortedEntities().length === 0 && hasMore()}>
        <div ref={setSentinel} class="h-px [overflow-anchor:none]" />
      </Show>
      <Show when={isLoadingMore()}>
        <div role="status" class="px-2 py-2 text-xs text-ink-muted">
          {t('common.loadingOptions')}
        </div>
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
          pending={creation.pending()}
          highlighted={listedCount() === selectedIndex()}
          inSheet={inSheet()}
          onChoose={() => fireAndForget(creation.choose(), 'property-picker')}
          onMouseEnter={() => {
            if (keyboardMode()) return;
            pointerIntentEntityId = undefined;
            setIntentEntityId(undefined);
            setSelectedIndex(listedCount());
            highlight.release();
            creation.hold(true);
          }}
        />
      </Show>
    </div>
  );
}
