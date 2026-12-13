import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import {
  disableCrmContactSearch,
  enableCrmRecordDeletion,
} from '@core/constant/featureFlags';
import { useDmActivityByUserId } from '@core/context/channels';
import type { EntityItem } from '@core/context/quickAccess';
import { useQuickAccess } from '@core/context/quickAccess/context';
import { toCrmContactItem } from '@core/context/quickAccess/crm-contacts';
import { contactUserItem } from '@core/context/quickAccess/person-items';
import { useUserId } from '@core/context/user';
import { anyAbortSignal } from '@core/util/abort-signal';
import { debouncedDependent } from '@core/util/debounce';
import { isCrmContactEntity } from '@entity/types/entity';
import { Telemetry } from '@macro-inc/observability';
import { createContactAliasWindow } from '@queries/contacts/alias-window';
import { queryReadyGate } from '@queries/gate';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { storageServiceClient } from '@service-storage/client';
import {
  crmAccessAllowed,
  crmAccessAuthority,
} from '@service-storage/crm-access-authority';
import { crmMailboxRemovalClient } from '@service-storage/crm-mailbox-removal';
import { hasGraphqlCacheHost } from '@service-storage/graphql-soup';
import { useQuery, useQueryClient } from '@tanstack/solid-query';
import { errAsync, type ResultAsync } from 'neverthrow';
import { type Accessor, createMemo } from 'solid-js';
import { match } from 'ts-pattern';
import { useCanUseCrm } from './can-use-crm';
import type { CrmRecordTarget } from './core/record';
import {
  type CrmContactMention,
  type CrmMentionLookupError,
  crmMentionAddress,
  crmMentionRecord,
  findCrmMentionRecordByAddress,
} from './mention-record';
import { createContactDiscovery } from './primitives/contact-discovery';
import { useSetCompanyHiddenMutation as createHiddenMutation } from './queries/companies';
import { useCrmContactsQuery } from './queries/contact-suggestions';
import {
  contactArchivedWithCompany,
  useCrmContactByEmailQuery as createContactByEmailQuery,
  useSetContactHiddenMutation as createContactHiddenMutation,
  useCrmContactsSharingAddressesQuery,
} from './queries/contacts';
import { toCrmContactEntity } from './queries/graphql';
import { createMailboxRemovalSource } from './queries/mailbox-removal';
import {
  companyMentionQueryOptions,
  crmMentionLookup,
} from './queries/mention-lookup';
import { keepCrmReadsCurrent } from './queries/remote-edits';
import { createRecordDeletionPermission } from './queries/team-config';

/** CRM record capabilities used by app-wide entity actions and user cards. */
export function useSetCompanyHiddenMutation() {
  return createHiddenMutation({
    storage: storageServiceClient,
    client: useQueryClient(),
  });
}
export function useSetContactHiddenMutation() {
  return createContactHiddenMutation({
    storage: storageServiceClient,
    client: useQueryClient(),
  });
}
export function useContactArchivedWithCompany() {
  const deps = { storage: storageServiceClient, client: useQueryClient() };
  return (contactId: string) => contactArchivedWithCompany(deps, contactId);
}
/**
 * Delete for app-wide CRM row menus: whether it shows, whether the caller's
 * role may delete, and its source. The role comes from the team's CRM
 * settings, read while Delete shows for an admin or owner who can use CRM;
 * until they are read nobody sees Delete.
 */
export function useCrmRecordDeletion() {
  const flag = useFeatureFlag(enableCrmRecordDeletion);
  const team = useCurrentTeamQuery();
  const client = useQueryClient();
  const userId = useUserId();
  const canUseCrm = useCanUseCrm();
  const teamId = () => (team.isSuccess ? team.data?.team.id : undefined);
  const canDelete = createRecordDeletionPermission(
    { storage: storageServiceClient, client },
    userId,
    team,
    () => flag().enabled && canUseCrm()
  );
  const source = createMailboxRemovalSource(
    {
      client,
      hasLiveCache: hasGraphqlCacheHost,
      removals: crmMailboxRemovalClient,
    },
    teamId,
    userId
  );
  const availability = (): 'loading' | 'on' | 'off' =>
    flag().loading ? 'loading' : flag().enabled ? 'on' : 'off';
  return { shown: () => flag().enabled, availability, canDelete, source };
}

export function useCrmContactByEmailQuery(
  teamId: Accessor<string>,
  email: Accessor<string>,
  enabled: Accessor<boolean>
) {
  const client = useQueryClient();
  // A teammate's archive or restore reaches the lookup only through this
  // reader; no CRM view need be open while a person card is.
  keepCrmReadsCurrent(client);
  return createContactByEmailQuery(
    { storage: storageServiceClient, client },
    teamId,
    email,
    () => enabled() && crmAccessAllowed()
  );
}

/** Resolve legacy company chips silently; the logo still uses the shared GraphQL preview. */
export function useCompanyMentionRecordId(
  mention: Accessor<CrmContactMention>
) {
  const address = () =>
    crmMentionAddress(mention())?.replace(/^@/, '').toLowerCase() ?? '';
  const query = useQuery(() =>
    companyMentionQueryOptions({
      account: crmAccessAuthority.account(),
      domain: address(),
      enabled:
        crmAccessAllowed() &&
        mention().isCompany &&
        !crmMentionRecord(mention()) &&
        !!address(),
      isAllowed: crmAccessAllowed,
      lookup: findContactMentionRecord,
    })
  );
  return () => {
    if (!crmAccessAllowed()) return undefined;
    const attached = crmMentionRecord(mention())?.id;
    if (attached) return attached;
    return queryReadyGate(query) ? (query.data ?? undefined) : undefined;
  };
}

const CRM_MENTION_LOOKUP_TIMEOUT_MS = 8_000;

/**
 * A contact chip without a CRM id, resolved against the team's CRM; a member
 * without CRM access is refused before asking.
 */
function findContactMentionRecord(
  mention: CrmContactMention,
  signal: AbortSignal | undefined
): ResultAsync<CrmRecordTarget | undefined, CrmMentionLookupError> {
  if (!crmAccessAllowed()) return errAsync({ kind: 'crm-access-denied' });
  const deadline = AbortSignal.timeout(CRM_MENTION_LOOKUP_TIMEOUT_MS);
  return findCrmMentionRecordByAddress(
    mention,
    crmMentionLookup({ storage: storageServiceClient }),
    signal ? anyAbortSignal([signal, deadline]) : deadline
  ).mapErr((errors) =>
    errors.some((error) => error.code === 'UNAUTHORIZED')
      ? { kind: 'signed-out' }
      : { kind: 'lookup-failed' }
  );
}

function lookupFailureMessage(
  mention: CrmContactMention,
  error: CrmMentionLookupError
): string | undefined {
  return match(error)
    .with({ kind: 'crm-access-denied' }, () => t('crm.accessDenied'))
    .with({ kind: 'signed-out' }, () => undefined)
    .with({ kind: 'lookup-failed' }, () =>
      t(
        mention.isCompany
          ? 'crm.mentionCompanyLookupFailed'
          : 'crm.mentionContactLookupFailed'
      )
    )
    .exhaustive();
}

/**
 * The record a contact chip or link names by address (a person's email, a
 * company's @domain). When there is none, a toast says why, unless the
 * reader has moved on (`signal` aborted) or is not signed in yet.
 */
export function findAddressedCrmRecord(
  mention: CrmContactMention,
  signal?: AbortSignal
): Promise<CrmRecordTarget | undefined> {
  return Telemetry.span('crm.mention_lookup', async (span) => {
    span.setAttr('crm.record_type', mention.isCompany ? 'company' : 'contact');
    const found = await findContactMentionRecord(mention, signal);
    if (signal?.aborted) {
      span.setAttr('crm.mention_lookup.outcome', 'abandoned');
      return;
    }
    if (found.isErr()) {
      span.setAttr('crm.mention_lookup.outcome', found.error.kind);
      const message = lookupFailureMessage(mention, found.error);
      if (message) toast.failure(message);
      return;
    }
    span.setAttr(
      'crm.mention_lookup.outcome',
      found.value ? 'found' : 'missing'
    );
    if (!found.value) {
      toast.failure(
        t(
          mention.isCompany
            ? 'crm.mentionCompanyNotFound'
            : 'crm.mentionContactNotFound'
        )
      );
    }
    return found.value;
  });
}

export { materializeCachedGraphqlCrmContacts } from './queries/graphql';

/** Server-filtered mention results include contacts beyond the initial cache feed. */
export function useCrmContactMentionSource(
  search: Accessor<string>,
  enabled: Accessor<boolean>,
  resolveUsers: Accessor<boolean> = () => true
) {
  const query = useCrmContactsQuery(
    { client: useQueryClient() },
    () => enabled() && crmAccessAllowed(),
    search
  );
  const entities = createMemo<EntityItem[]>(() =>
    crmAccessAllowed() && queryReadyGate(query)
      ? query.data.pages.flatMap((page) =>
          page.contacts.map((record) =>
            toCrmContactItem(toCrmContactEntity(record))
          )
        )
      : []
  );
  const aliases = createContactAliasWindow({
    rows: entities,
    email: (item) =>
      (item.data.type === 'crm_contact' ? item.data.email : '') ?? '',
    search,
    enabled,
    resolveUsers,
    // A failed page ends paging, so a menu reading on scroll cannot repeat it.
    hasMore: () => !!query.hasNextPage && !query.isFetchNextPageError,
    loadMore: async () => {
      await query.fetchNextPage();
    },
  });
  const activity = useDmActivityByUserId();
  return {
    entities: aliases.rows,
    windowKey: aliases.windowKey,
    users: () =>
      aliases
        .users()
        .map((user) =>
          contactUserItem({ ...user, lastInteraction: activity().get(user.id) })
        ),
    totalCount: () => aliases.rows().length,
    hasMore: aliases.hasMore,
    isLoading: () => query.isLoading || aliases.loading(),
    isLoadingMore: () => query.isFetchingNextPage || aliases.isLoadingMore(),
    loadMore: aliases.loadMore,
    error: () => query.error ?? undefined,
    // A failed later page is the next one to read; a failed first page is
    // read from the start.
    retry: async () => {
      if (query.isFetchNextPageError) await query.fetchNextPage();
      else await query.refetch();
    },
  };
}

const CONTACT_SEARCH_DEBOUNCE_MS = 250;

/**
 * The other people in a person's team who hold one of their addresses. The
 * search below lists one person per primary address, so a merge reaches the
 * rest through this. It only adds to the search: when it fails, for one on a
 * server without it, nobody more is listed and the search works as before.
 */
export function useCrmContactsSharingAddresses(
  contactId: Accessor<string | undefined>
) {
  const allowed = () => crmAccessAuthority.allowed();
  const query = useCrmContactsSharingAddressesQuery(
    { storage: storageServiceClient, client: useQueryClient() },
    contactId,
    allowed
  );
  return {
    contacts: () =>
      allowed() && queryReadyGate(query)
        ? query.data.map((contact) => ({
            id: contact.id,
            name: contact.name?.trim() || contact.email || '',
            email: contact.email,
            sharedAddresses: contact.sharedAddresses,
            companyName: contact.companyName,
          }))
        : [],
    isLoading: () => allowed() && query.isLoading,
  };
}

/**
 * Every CRM contact the server matches for a typed query, page by page. Like
 * the People list, it lists one person per primary address; a merge finds
 * the others through {@link useCrmContactsSharingAddresses}.
 */
export function useCrmContactSearch(search: Accessor<string>) {
  const contactSearchDisabled = useFeatureFlag(disableCrmContactSearch);
  const query = debouncedDependent(
    () => search().trim(),
    CONTACT_SEARCH_DEBOUNCE_MS
  );
  // Records, not an entry point: fetch and list them only while access is
  // proven, so cached pages don't outlive a lapse in it.
  const allowed = () => crmAccessAuthority.allowed();
  const server = useCrmContactsQuery(
    { client: useQueryClient() },
    () => allowed() && !contactSearchDisabled().enabled && query().length > 0,
    query
  );
  // Until typing settles, the pages answer an earlier search: list none of
  // them, and count the wait as loading.
  const settling = () => search().trim() !== query();
  return {
    contacts: () =>
      allowed() && !settling() && queryReadyGate(server)
        ? server.data.pages.flatMap((page) =>
            page.contacts.map(toCrmContactEntity)
          )
        : [],
    isLoading: () =>
      search().trim().length > 0 &&
      (!allowed() || settling() || (query().length > 0 && server.isLoading)),
    hasMore: () => !!server.hasNextPage && !server.isFetchNextPageError,
    isLoadingMore: () => server.isFetchingNextPage,
    loadMore: async () => {
      await server.fetchNextPage();
    },
    error: () => server.error ?? undefined,
    // A failed later page is the next one to read; a failed first page is
    // read from the start.
    retry: async () => {
      if (server.isFetchNextPageError) await server.fetchNextPage();
      else await server.refetch();
    },
  };
}

/** Contacts matching a typed query in Cmd+K and phone search: cached matches
 * at once, then authorized server pages across the viewer's CRM-enabled teams
 * beyond the cached rows. Each typed word matches as an unbroken run, as the
 * rest of those menus match. */
export function useCrmContactDiscovery(
  search: Accessor<string>,
  active: Accessor<boolean>
) {
  const contactSearchDisabled = useFeatureFlag(disableCrmContactSearch);
  const query = () => search().trim();
  const enabled = () =>
    crmAccessAllowed() &&
    !contactSearchDisabled().enabled &&
    active() &&
    query().length > 0;
  const serverQuery = debouncedDependent(query, CONTACT_SEARCH_DEBOUNCE_MS);
  const cached = useQuickAccess().useList({
    buckets: ['crm_contact'],
    searchTerm: query,
    unbrokenTermsOnly: true,
    enabled,
  });
  const server = useCrmContactsQuery(
    { client: useQueryClient() },
    () => enabled() && serverQuery().length > 0,
    serverQuery
  );
  const discovery = createContactDiscovery({
    query,
    active: enabled,
    cached: {
      contacts: () =>
        cached
          .items()
          .flatMap((item) =>
            item.kind === 'entity' && isCrmContactEntity(item.data)
              ? [item.data]
              : []
          ),
      isLoading: cached.isLoading,
      hasMore: cached.hasMore,
      isLoadingMore: cached.isLoadingMore,
      loadMore: cached.loadMore,
    },
    server: {
      query: serverQuery,
      answer: () =>
        queryReadyGate(server)
          ? {
              query: server.data.pages[0]?.search ?? '',
              contacts: server.data.pages.flatMap((page) =>
                page.contacts.map(toCrmContactEntity)
              ),
            }
          : undefined,
      error: () => server.error ?? undefined,
      isLoading: () => server.isLoading,
      hasMore: () => server.hasNextPage,
      isLoadingMore: () => server.isFetchingNextPage,
      loadMore: async () => {
        await server.fetchNextPage();
      },
      refresh: async () => {
        await server.refetch({ throwOnError: true });
      },
    },
  });
  const aliases = createContactAliasWindow({
    rows: discovery.contacts,
    email: (contact) => contact.email ?? '',
    search: query,
    enabled,
    hasMore: discovery.hasMore,
    loadMore: discovery.loadMore,
  });
  const activity = useDmActivityByUserId();
  return {
    ...discovery,
    contacts: aliases.rows,
    windowKey: aliases.windowKey,
    users: () =>
      aliases
        .users()
        .map((user) =>
          contactUserItem({ ...user, lastInteraction: activity().get(user.id) })
        ),
    isLoading: () => discovery.isLoading() || aliases.loading(),
    error: () => discovery.error() ?? aliases.error() ?? undefined,
    hasMore: aliases.hasMore,
    isLoadingMore: () => discovery.isLoadingMore() || aliases.isLoadingMore(),
    loadMore: aliases.loadMore,
  };
}
