import { useEmail, useUserId } from '@core/context/user';
import { type IUser, useAugmentUserWithDmActivity } from '@core/user';
import {
  capPeople,
  rankAgentsAfterPeople,
} from '@core/user/people-before-agents';
import { createFreshSearch } from '@core/util/freshSort';
import type { EmailEntity } from '@entity';
import { createEmailsInfiniteQuery } from '@entity';
import { usePinnedContactUsers } from '@queries/contacts/use-directory';
import { useSearchSoupQuery } from '@queries/soup/search';
import { debounce } from '@solid-primitives/scheduled';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
} from 'solid-js';
import {
  addressedPeople,
  completeAddress,
  createAddressLookup,
} from '../../editors/selectors/address-lookup';
import { createDatabaseRowSearchRows } from '../../editors/selectors/database-row-search-rows';
import {
  type CombinedEntity,
  createEntitySearchConfig,
  createRosterSearch,
  getEntitySearchText,
  getEntityTimestampedItem,
  getEntityType,
  isChannelEntity,
  quickAccessItemToEntity,
  sortEntitiesWithSelfFirst,
  threadMapper,
  useQuickAccessEntities,
  userToEntity,
} from '../../editors/selectors/entityUtils';
import type { Property, PropertyDefinitionDomain } from '../../types';

type EntityPropertyOptions = {
  /** Explicit USER pool replacing Quick Access people. */
  users?: Accessor<IUser[] | undefined>;
  /** Keep selected entities available beyond the initial result limit. */
  selectedIds?: Accessor<string[] | undefined>;
  /** Resolve personal selection labels independently of the suggestion window. */
  selectedUserIds?: Accessor<Iterable<string>>;
  /** A complete typed address names that exact person, also outside `users`. */
  addressLookup?: Accessor<boolean>;
  /** People outside the team, listed beyond the browsing limit. */
  outsideTeam?: Accessor<((id: string) => boolean) | undefined>;
};

export function useEntitiesForProperty(
  property: Accessor<Property | PropertyDefinitionDomain | undefined>,
  searchQuery: Accessor<string>,
  options?: EntityPropertyOptions
) {
  const [searchTerm, setSearchTerm] = createSignal('');

  // Debounce search term updates
  const debouncedSetSearchTerm = debounce(
    (term: string) => setSearchTerm(term.toLowerCase()),
    60
  );
  createEffect(() => debouncedSetSearchTerm(searchQuery()));

  const augmentUserWithDmActivity = useAugmentUserWithDmActivity();

  // Get current user info for same-domain boost and self-boost in search
  const currentUserEmail = useEmail();
  const currentUserId = useUserId();
  const currentUserDomain = createMemo(() => {
    const email = currentUserEmail();
    return email ? email.split('@')[1] : undefined;
  });

  const specificEntityType = () => property()?.specificEntityType;

  // Get items from quickAccess based on entity type
  const { items: quickAccessItems } = useQuickAccessEntities(
    specificEntityType,
    searchTerm,
    () =>
      specificEntityType() !== 'DATABASE_ROW' &&
      !(specificEntityType() === 'USER' && options?.users?.() !== undefined)
  );

  const databaseRows = createDatabaseRowSearchRows(
    specificEntityType,
    searchTerm
  );

  // Email queries for THREAD type or generic ENTITY (no specific type)
  const needsEmailSearch = () =>
    specificEntityType() === 'THREAD' || !specificEntityType();

  const emailsQuery = createEmailsInfiniteQuery(() => ({ view: 'all' }), {
    disabled: () => !needsEmailSearch(),
  });
  const emails = () => emailsQuery.data ?? [];

  // Server-side email search
  const emailSearchQuery = useSearchSoupQuery(
    () => ({
      params: { page_size: 20 },
      body: {
        query: searchTerm(),
        match_type: 'partial' as const,
        include: ['emails' as const],
        search_on: 'name' as const,
      },
    }),
    () => ({
      enabled: needsEmailSearch() && !!searchTerm(),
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

  const pinnedUsers = usePinnedContactUsers(
    () => options?.selectedUserIds?.() ?? [],
    () =>
      (!specificEntityType() || specificEntityType() === 'USER') &&
      options?.users?.() === undefined
  );

  // Convert quickAccess items to CombinedEntity format
  const entities = createMemo((): CombinedEntity[] => {
    const entityType = specificEntityType();

    // An explicit user pool replaces the quick-access people list.
    if (entityType === 'USER') {
      const pool = options?.users?.();
      if (pool) {
        return pool.map((user) =>
          userToEntity(augmentUserWithDmActivity(user))
        );
      }
    }

    // For THREAD type, use email data (not in quickAccess yet)
    if (entityType === 'THREAD') {
      return emails().map(threadMapper);
    }

    // For DATABASE_ROW type, use server-backed row search directly.
    if (entityType === 'DATABASE_ROW') {
      return databaseRows.entities();
    }

    // Convert quickAccess items to CombinedEntity
    const items = quickAccessItems();
    const converted: CombinedEntity[] = pinnedUsers().map(userToEntity);
    const pinnedIds = new Set(converted.map((item) => item.id));

    for (const item of items) {
      if (pinnedIds.has(item.id)) continue;
      // Augment users with DM activity
      if (item.kind === 'user') {
        const augmentedUser = augmentUserWithDmActivity(item.data);
        converted.push(userToEntity(augmentedUser));
      } else {
        const entity = quickAccessItemToEntity(item);
        const type = getEntityType(entity);
        if (type && (!entityType || type === entityType)) {
          converted.push(entity);
        }
      }
    }

    // For generic entity type, also include emails
    if (!entityType) {
      converted.push(...emails().map(threadMapper));
    }

    return converted;
  });

  const lookupAddress = () => options?.addressLookup?.() ?? false;
  const typedAddress = createAddressLookup({
    enabled: lookupAddress,
    text: searchQuery,
    listed: (address) =>
      entities().some(
        (entity) =>
          entity.kind === 'user' && entity.data.email.toLowerCase() === address
      ),
  });

  // search function for fuzzy matching
  const rosterSearch = createRosterSearch(currentUserDomain, currentUserId);
  const entitySearch = createFreshSearch<CombinedEntity>({
    config: createEntitySearchConfig(currentUserDomain, currentUserId),
    getName: getEntitySearchText,
    isChannelItem: isChannelEntity,
    getTimestamp: getEntityTimestampedItem,
  });

  // get filtered entities based on search query
  const filteredEntities = createMemo(() => {
    const query = searchTerm();
    const available = entities();
    const userId = currentUserId();

    const MAX_RESULTS = 50;

    // A complete address is an identity: it lists that person alone, once
    // their account is found if nobody listed them.
    const address = lookupAddress()
      ? completeAddress(searchQuery())
      : undefined;
    if (address) return addressedPeople(available, address, typedAddress());

    // Dedicated database-row properties return server-ranked matches directly.
    if (specificEntityType() === 'DATABASE_ROW') {
      return available.slice(0, MAX_RESULTS);
    }

    // When no search query, sort self to top BEFORE slicing
    if (!query) {
      const ordered = sortEntitiesWithSelfFirst(available, userId);
      const visible = options?.users?.()
        ? capPeople(
            ordered,
            (entity) => entity.id,
            MAX_RESULTS,
            options.outsideTeam?.()
          )
        : ordered.slice(0, MAX_RESULTS);
      const selectedIds = options?.selectedIds?.();
      if (selectedIds) {
        for (const entity of available) {
          if (!selectedIds.includes(entity.id)) continue;
          if (visible.some((item) => item.id === entity.id)) continue;

          visible.push(entity);
        }
      }
      return visible;
    }

    const localResults = options?.users?.()
      ? capPeople(
          rankAgentsAfterPeople(
            rosterSearch(available, query),
            (entity) => entity.id
          ),
          (entity) => entity.id,
          MAX_RESULTS
        )
      : entitySearch(available, query)
          .slice(0, MAX_RESULTS)
          .map((result) => result.item);

    const serverMatches = [
      ...(needsEmailSearch() ? serverEmails() : []),
      ...databaseRows.entities(),
    ];
    if (serverMatches.length > 0) {
      const localIds = new Set(localResults.map((e) => e.id));
      const serverResults = serverMatches.filter((e) => !localIds.has(e.id));
      return [...localResults, ...serverResults].slice(0, MAX_RESULTS);
    }

    return localResults;
  });

  return {
    entities: filteredEntities,
    typedAddress,
  };
}
