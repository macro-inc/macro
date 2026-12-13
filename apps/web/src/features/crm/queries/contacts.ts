import { captureQueryAuthorization } from '@app/lib/urql-solid/authorization';
import { startUiOperation } from '@app/observability/ui-operation';
import { fireAndForget } from '@core/util/fireAndForget';
import { throwOnErr } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import { refreshActiveGraphqlSoupQueries } from '@queries/soup/graphql/active-queries';
import { soupKeys } from '@queries/soup/keys';
import { prepareCrmContactEdit } from '@service-storage/crm-contact-edit';
import { invalidateCachedCrmContacts } from '@service-storage/crm-contacts';
import { forgetMergedCrmRecords } from '@service-storage/crm-record-merge';
import { prepareCrmVisibilityWrite } from '@service-storage/crm-visibility';
import type { CrmContactDetailResponse } from '@service-storage/generated/schemas/crmContactDetailResponse';
import type { CrmContactResponse } from '@service-storage/generated/schemas/crmContactResponse';
import {
  type Query,
  type QueryClient,
  queryOptions,
  useMutation,
  useQuery,
} from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import {
  createKeyedSerializer,
  type KeyedSerializer,
} from '../../database/core/keyed-serializer';
import { contactCompanySummary, contactEmails } from '../core/contact';
import type { CrmRecordDependencies } from './dependencies';
import { crmKeys } from './keys';
import { inputCanIncludeCrmContacts } from './list-refresh';
import { invalidatePipelineRecordQueries } from './pipeline-record-previews';
import { readFailedRecordAgainOnOpen } from './record-ready-gate';
import { readRecord } from './record-refusal';
import {
  refreshVisibilityDetails,
  showVisibilityChange,
  visibilityDetailsFilter,
  visibilityQueryFilter,
} from './visibility-refresh';

const CONTACT_STALE_TIME = 60 * 1000;

function crmContactByEmailQueryOptions(
  deps: CrmRecordDependencies,
  teamId: string,
  email: string
) {
  const normalizedEmail = email.trim().toLowerCase();
  return queryOptions({
    queryKey: crmKeys.contactByEmail(teamId, normalizedEmail).queryKey,
    queryFn: async ({ signal }) => {
      const { contact } = await throwOnErr(() =>
        deps.storage.getContactByEmail({
          email: normalizedEmail,
          signal,
        })
      );
      if (contact && !signal.aborted) {
        // The by-email answer carries no company summary; keep the cached
        // one while it is still of the contact's company.
        deps.client.setQueryData<CrmContactDetailResponse>(
          crmKeys.contact(contact.id).queryKey,
          (current) =>
            current?.company && current.company.id === contact.companyId
              ? { ...contact, company: current.company }
              : contact
        );
      }
      return contact;
    },
    staleTime: CONTACT_STALE_TIME,
  });
}

/** Resolves a team CRM contact by email and primes its detail cache. */
export function useCrmContactByEmailQuery(
  deps: CrmRecordDependencies,
  teamId: Accessor<string>,
  email: Accessor<string>,
  enabled: Accessor<boolean>
) {
  return useQuery(
    () => ({
      ...crmContactByEmailQueryOptions(deps, teamId(), email()),
      enabled: enabled() && !!teamId() && !!email(),
      // A card reads its answer again each time it opens, as a record view
      // does: a teammate's archive or restore made while no card or CRM view
      // was open reached no reader.
      refetchOnMount: 'always' as const,
    }),
    () => deps.client
  );
}

function contactsSharingAddressesQueryOptions(
  deps: CrmRecordDependencies,
  contactId: string
) {
  return queryOptions({
    queryKey: crmKeys.contactsSharingAddresses(contactId).queryKey,
    queryFn: async ({ signal }) => {
      const { contacts } = await throwOnErr(() =>
        deps.storage.listContactsSharingAddresses({ contactId, signal })
      );
      return contacts;
    },
  });
}

/**
 * The people who hold one of a person's addresses, read again each time a
 * merge opens: people listings keep one person per primary address, so this
 * is how a merge reaches the others.
 */
export function useCrmContactsSharingAddressesQuery(
  deps: CrmRecordDependencies,
  contactId: Accessor<string | undefined>,
  enabled: Accessor<boolean>
) {
  return useQuery(
    () => ({
      ...contactsSharingAddressesQueryOptions(deps, contactId() ?? ''),
      enabled: enabled() && !!contactId(),
      // Forgotten once the dialog closes, so a reopened merge never lists,
      // even briefly, someone just merged away.
      gcTime: 0,
    }),
    () => deps.client
  );
}

function contactQueryOptions(deps: CrmRecordDependencies, contactId: string) {
  return queryOptions({
    queryKey: crmKeys.contact(contactId).queryKey,
    queryFn: async ({ signal }) => {
      if (!contactId) {
        throw new Error('contact id is required to fetch contact');
      }
      const canCache = captureQueryAuthorization();
      const contact = await readRecord(deps, () =>
        throwOnErr(() => deps.storage.getContact({ contactId, signal }))
      );
      // A merged contact's id answers with the contact it was merged into,
      // which its view then opens under that contact's own id.
      if (contact.id.toLowerCase() !== contactId.toLowerCase() && canCache()) {
        const survivor = crmKeys.contact(contact.id).queryKey;
        // An entry already there is as fresh as its own read made it.
        if (deps.client.getQueryData(survivor) === undefined)
          deps.client.setQueryData(survivor, contact);
        fireAndForget(
          forgetMergedCrmRecords({
            companies: [],
            contacts: [contactId.toLowerCase()],
          }),
          'crm'
        );
      }
      return contact;
    },
    staleTime: CONTACT_STALE_TIME,
    enabled: !!contactId,
  });
}

/**
 * Whether the person is archived with their company, from a fresh read of
 * the person: restoring them alone would leave them archived.
 */
export async function contactArchivedWithCompany(
  deps: CrmRecordDependencies,
  contactId: string
): Promise<boolean> {
  const contact = await deps.client.fetchQuery({
    ...contactQueryOptions(deps, contactId),
    staleTime: 0,
  });
  return !!contactCompanySummary(contact)?.hidden;
}

/**
 * Fetches a single CRM contact by id via `GET /crm/contacts/{id}`.
 * The endpoint is role-aware: admins/owners see hidden contacts too,
 * non-admins get 404 on hidden rows. The frontend doesn't branch — it
 * just calls the endpoint and trusts the response.
 */
export function useContactQuery(
  deps: CrmRecordDependencies,
  contactId: Accessor<string>
) {
  readFailedRecordAgainOnOpen(
    deps.client,
    () => crmKeys.contact(contactId()).queryKey
  );
  return useQuery(
    () => contactQueryOptions(deps, contactId()),
    () => deps.client
  );
}

/**
 * Renames a contact via `PUT /crm/contacts/{id}/name`. Unlike company names
 * there is no global directory involved — `crm_contacts.name` is already
 * team-scoped, so the write is a plain overwrite. Optimistically updates the
 * contact detail cache (with rollback on error) so the title flips
 * immediately, then invalidates it plus the parent company's Team list and
 * soup so every listing picks up the new name.
 */
export function useSetContactNameMutation(deps: CrmRecordDependencies) {
  return useMutation(
    () => ({
      mutationFn: ({
        contactId,
        name,
      }: {
        contactId: string;
        companyId?: string | null;
        name: string;
      }) => throwOnErr(() => deps.storage.setContactName({ contactId, name })),
      onMutate: async ({ contactId, name }) => {
        const canCache = captureQueryAuthorization();
        const queryKey = crmKeys.contact(contactId).queryKey;
        await deps.client.cancelQueries({ queryKey });
        if (!canCache()) return;
        const previous = deps.client.getQueryData<CrmContactResponse>(queryKey);
        if (previous) {
          deps.client.setQueryData<CrmContactResponse>(queryKey, {
            ...previous,
            name,
          });
        }
        return { previous, optimisticName: name, canCache };
      },
      // Roll back only if the cache still holds this mutation's optimistic
      // name — a stale failure must not clobber a newer rename's update.
      onError: (_err, { contactId }, context) => {
        if (context?.canCache() && context.previous) {
          deps.client.setQueryData<CrmContactResponse>(
            crmKeys.contact(contactId).queryKey,
            (current) =>
              current?.name === context.optimisticName
                ? context.previous
                : current
          );
        }
      },
      onSettled: async (_data, err, { contactId, companyId }, context) => {
        await invalidateCachedCrmContacts(contactId);
        return Promise.all([
          deps.client.invalidateQueries({
            queryKey: crmKeys.contact(contactId).queryKey,
          }),
          companyId &&
            deps.client.invalidateQueries({
              queryKey: crmKeys.companyContacts(companyId).queryKey,
            }),
          deps.client.invalidateQueries({ queryKey: soupKeys._def }),
          !err &&
            invalidatePipelineRecordQueries(
              deps.client,
              [contactId],
              context?.canCache
            ),
          // The rename writes no Soup row and the cache dropped the contact,
          // so the lists that held it read it again.
          refreshActiveGraphqlSoupQueries({
            where: inputCanIncludeCrmContacts,
          }),
        ]);
      },
    }),
    () => deps.client
  );
}

/**
 * Puts a confirmed LinkedIn link into the contact's detail and every
 * address lookup that resolved to the contact (the hover card's read). Only
 * the link changes: nothing else in the contact moved.
 */
export function publishContactPhones(
  client: QueryClient,
  contact: Pick<CrmContactResponse, 'id' | 'phones' | 'updatedAt'>
) {
  const phones = contact.phones ?? [];
  const { updatedAt } = contact;
  client.setQueryData<CrmContactResponse>(
    crmKeys.contact(contact.id).queryKey,
    (current) => current && { ...current, phones, updatedAt }
  );
  client.setQueriesData<CrmContactResponse | null>(
    { queryKey: crmKeys.contactByEmail._def },
    (current) =>
      current?.id === contact.id ? { ...current, phones, updatedAt } : current
  );
}

export function publishContactLinkedin(
  client: QueryClient,
  contact: Pick<CrmContactResponse, 'id' | 'linkedinUrl' | 'updatedAt'>
) {
  const linkedinUrl = contact.linkedinUrl ?? null;
  const { updatedAt } = contact;
  client.setQueryData<CrmContactResponse>(
    crmKeys.contact(contact.id).queryKey,
    (current) => current && { ...current, linkedinUrl, updatedAt }
  );
  client.setQueriesData<CrmContactResponse | null>(
    { queryKey: crmKeys.contactByEmail._def },
    (current) =>
      current?.id === contact.id
        ? { ...current, linkedinUrl, updatedAt }
        : current
  );
}

/**
 * Puts a confirmed role into the contact's detail and every address lookup
 * that resolved to the contact. Only the role changes.
 */
export function publishContactRole(
  client: QueryClient,
  contact: Pick<CrmContactResponse, 'id' | 'role' | 'updatedAt'>
) {
  const role = contact.role ?? null;
  const { updatedAt } = contact;
  client.setQueryData<CrmContactResponse>(
    crmKeys.contact(contact.id).queryKey,
    (current) => current && { ...current, role, updatedAt }
  );
  client.setQueriesData<CrmContactResponse | null>(
    { queryKey: crmKeys.contactByEmail._def },
    (current) =>
      current?.id === contact.id ? { ...current, role, updatedAt } : current
  );
}

/** Detail and address reads that show a contact's editable fields. */
function showsContactDetails(contactId: string) {
  return (query: Query): boolean => {
    const key = query.queryKey;
    if (key[0] !== 'crm') return false;
    if (key[1] === 'contact') return key[2] === contactId;
    if (key[1] !== 'contactByEmail') return false;
    const data = query.state.data;
    return (
      !!data &&
      typeof data === 'object' &&
      'id' in data &&
      data.id === contactId
    );
  };
}

/**
 * Fetching address lookups without a contact, including a cached miss: the
 * cached identity cannot name them, but a stale answer could replace the save.
 */
function unresolvedLookupsOf(
  contact: Pick<CrmContactResponse, 'email' | 'emails'>
) {
  const emails = new Set(
    contactEmails(contact).map((email) => email.trim().toLowerCase())
  );
  return (query: Query): boolean => {
    const key = query.queryKey;
    return (
      key[0] === 'crm' &&
      key[1] === 'contactByEmail' &&
      typeof key[3] === 'string' &&
      emails.has(key[3]) &&
      query.state.data == null &&
      query.state.fetchStatus === 'fetching'
    );
  };
}

/**
 * Saves one of the contact's own fields, then shows the server's answer in
 * the contact's detail and address lookups.
 */
async function saveContactField(
  deps: CrmRecordDependencies,
  contactId: string,
  save: () => Promise<CrmContactResponse>,
  publish: (client: QueryClient, contact: CrmContactResponse) => void
): Promise<CrmContactResponse> {
  const canCache = captureQueryAuthorization();
  const contact = await save();
  // A read sent before the write would put the old value back. A first
  // address lookup is cancelled too and asked again after the write.
  const shows = showsContactDetails(contactId);
  const unresolved = deps.client
    .getQueryCache()
    .findAll({ predicate: unresolvedLookupsOf(contact) });
  await deps.client.cancelQueries({
    predicate: (query) => shows(query) || unresolved.includes(query),
  });
  if (canCache()) publish(deps.client, contact);
  deps.client.refetchQueries({
    predicate: (query) => unresolved.includes(query),
    type: 'active',
  });
  return contact;
}

async function saveContactLinkedin(
  deps: CrmRecordDependencies,
  contactId: string,
  url: string | null
): Promise<CrmContactResponse> {
  return Telemetry.span('crm.contact_linkedin', async (span) => {
    span.setAttr('crm.record_id', contactId);
    span.setAttr('crm.cleared', url === null);
    return saveContactField(
      deps,
      contactId,
      // Never trace the link itself.
      () =>
        span.span('crm.contact_linkedin.save', () =>
          throwOnErr(() =>
            url === null
              ? deps.storage.removeContactLinkedin({ contactId })
              : deps.storage.setContactLinkedin({ contactId, url })
          )
        ),
      publishContactLinkedin
    );
  });
}

async function saveContactRole(
  deps: CrmRecordDependencies,
  contactId: string,
  role: string | null
): Promise<CrmContactResponse> {
  const lists = prepareCrmContactEdit();
  return Telemetry.span('crm.contact_role', async (span) => {
    span.setAttr('crm.record_id', contactId);
    span.setAttr('crm.cleared', role === null);
    const contact = await saveContactField(
      deps,
      contactId,
      () =>
        span.span('crm.contact_role.save', () =>
          throwOnErr(() =>
            role === null
              ? deps.storage.removeContactRole({ contactId })
              : deps.storage.setContactRole({ contactId, role })
          )
        ),
      publishContactRole
    );
    // People rows read the role from the GraphQL cache's contact record.
    await span.span('crm.contact_role.cache', () => lists.commitRole(contact));
    return contact;
  });
}

/**
 * Sets (`url`) or removes (`null`) a contact's LinkedIn link via
 * `PUT`/`DELETE /crm/contacts/{id}/linkedin`. The server stores the link in
 * one form, so the screen shows its answer, not the text typed; the editor
 * stays open while it saves.
 */
export function useSetContactLinkedinMutation(deps: CrmRecordDependencies) {
  return useMutation(
    () => ({
      mutationFn: ({
        contactId,
        url,
      }: {
        contactId: string;
        url: string | null;
      }) => saveContactLinkedin(deps, contactId, url),
    }),
    () => deps.client
  );
}

/**
 * Sets (`role`) or removes (`null`) a contact's role via
 * `PUT`/`DELETE /crm/contacts/{id}/role`. The server stores the role trimmed,
 * so the screen shows its answer; the editor stays open while it saves.
 */
export function useSetContactRoleMutation(deps: CrmRecordDependencies) {
  return useMutation(
    () => ({
      mutationFn: ({
        contactId,
        role,
      }: {
        contactId: string;
        role: string | null;
      }) => saveContactRole(deps, contactId, role),
    }),
    () => deps.client
  );
}

const PHONE_SAVES = new WeakMap<QueryClient, KeyedSerializer>();

export async function saveContactPhones(
  deps: {
    client: QueryClient;
    storage: Pick<CrmRecordDependencies['storage'], 'setContactPhones'>;
  },
  contactId: string,
  phones: string[],
  append = false
): Promise<CrmContactResponse> {
  const canCache = captureQueryAuthorization();
  let saves = PHONE_SAVES.get(deps.client);
  if (!saves) {
    saves = createKeyedSerializer();
    PHONE_SAVES.set(deps.client, saves);
  }
  return saves.run(contactId, async () => {
    if (!canCache())
      throw new Error('CRM access changed before the phone save');
    const operation = startUiOperation('crm.contact_phones', {
      attributes: {
        'crm.record_id': contactId,
        'crm.phone_count': phones.length,
      },
    });
    const span = operation.span;
    try {
      // Never trace the numbers.
      const contact = await span.span('crm.contact_phones.save', () =>
        throwOnErr(() =>
          deps.storage.setContactPhones({
            contactId,
            phones,
            ...(append ? { append: true } : {}),
          })
        )
      );
      // A read sent before the write would put the old numbers back. A first
      // address lookup is cancelled too and asked again after the write.
      const shows = showsContactDetails(contactId);
      const unresolved = deps.client
        .getQueryCache()
        .findAll({ predicate: unresolvedLookupsOf(contact) });
      await deps.client.cancelQueries({
        predicate: (query) => shows(query) || unresolved.includes(query),
      });
      if (canCache()) publishContactPhones(deps.client, contact);
      fireAndForget(
        span.run(() =>
          deps.client.refetchQueries({
            predicate: (query) =>
              unresolved.includes(query) ||
              (shows(query) && query.state.data === undefined),
            type: 'active',
          })
        ),
        'crm'
      );
      operation.afterPaint();
      return contact;
    } catch (error) {
      span.error('CRM phone save failed');
      operation.finish('error');
      throw error;
    }
  });
}

/**
 * Replaces a contact's numbers via `PUT /crm/contacts/{id}/phones`.
 * The server normalizes every number, so the screen shows its answer, not the text typed; the editor
 * stays open while it saves.
 */
export function useSetContactPhonesMutation(deps: CrmRecordDependencies) {
  return useMutation(
    () => ({
      mutationFn: ({
        contactId,
        phones,
      }: {
        contactId: string;
        phones: string[];
      }) => saveContactPhones(deps, contactId, phones),
    }),
    () => deps.client
  );
}

/**
 * Toggles `crm_contacts.hidden` via `PUT /crm/contacts/{id}/hidden`.
 * Hidden contacts disappear from normal company Team lists for every role
 * and from any soup surface that filters them. Authorized detail reads still
 * include hidden contacts for restoration.
 *
 * Settles once the person and the normalized cache show the change; active
 * contact, company and soup queries refetch afterwards in the visibility
 * trace. Inactive company queries become stale and reload when revisited.
 */
export function useSetContactHiddenMutation(deps: CrmRecordDependencies) {
  return useMutation(
    () => ({
      mutationFn: ({
        contactId,
        hidden,
      }: {
        contactId: string;
        hidden: boolean;
      }) =>
        Telemetry.span('crm.visibility_change', async (span) => {
          span.setAttr('crm.record_type', 'contact');
          span.setAttr('crm.record_id', contactId);
          span.setAttr('crm.hidden', hidden);
          try {
            const cacheWrite = prepareCrmVisibilityWrite();
            const result = await throwOnErr(() =>
              deps.storage.setContactHidden({ contactId, hidden })
            );
            if (!cacheWrite.isCurrent()) return result;
            const change = {
              kind: 'contact' as const,
              id: contactId,
              hidden,
            };
            const patched = await showVisibilityChange(
              span,
              deps.client,
              change,
              () =>
                // A restored contact stays hidden while its company is,
                // which only the re-read knows.
                cacheWrite.commit({
                  contactIds: hidden ? [contactId] : [],
                  hidden,
                }),
              cacheWrite.isCurrent
            );
            // The person shows the change, so the confirmation can close
            // while the lists that hold them read again.
            const refreshing = span.span(
              'crm.visibility_change.refresh',
              async (refresh) => {
                try {
                  if (!cacheWrite.isCurrent()) return;
                  await Promise.all([
                    refreshVisibilityDetails(
                      deps.client,
                      change,
                      patched,
                      cacheWrite.isCurrent
                    ),
                    // Both ways contact lists read again: a hidden contact
                    // can hand its email to another the cache cannot vouch
                    // for, as an email edit can.
                    refreshActiveGraphqlSoupQueries({
                      where: inputCanIncludeCrmContacts,
                    }),
                    deps.client.invalidateQueries({
                      predicate: visibilityQueryFilter(change),
                    }),
                    deps.client.invalidateQueries({
                      predicate: visibilityDetailsFilter(change),
                      // Confirmed flags are already patched; refresh on the next visit.
                      refetchType: 'none',
                    }),
                    deps.client.refetchQueries({
                      type: 'active',
                      predicate: (query) =>
                        query.state.data === undefined &&
                        visibilityDetailsFilter(change)(query),
                    }),
                  ]);
                } catch (error) {
                  refresh.error('Contact visibility refresh failed');
                  Telemetry.error(error);
                }
              }
            );
            fireAndForget(refreshing, 'crm.visibility_change.refresh');
            span.setAttr('crm.visibility.outcome', 'success');
            return result;
          } catch (error) {
            span.setAttr('crm.visibility.outcome', 'error');
            span.error('Contact visibility update failed');
            throw error;
          }
        }),
    }),
    () => deps.client
  );
}
