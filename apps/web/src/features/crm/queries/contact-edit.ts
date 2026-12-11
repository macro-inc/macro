import { fireAndForget } from '@core/util/fireAndForget';
import { throwOnErr } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import { refreshActiveGraphqlSoupQueries } from '@queries/soup/graphql/active-queries';
import { prepareCrmContactEdit } from '@service-storage/crm-contact-edit';
import type { CrmCompanyResponse } from '@service-storage/generated/schemas/crmCompanyResponse';
import type { CrmContactResponse } from '@service-storage/generated/schemas/crmContactResponse';
import { useMutation } from '@tanstack/solid-query';
import {
  type ContactEmailChange,
  type CrmContact,
  contactCompanySummary,
} from '../core/contact';
import {
  contactEditDetailsFilter,
  sameContactIdentity,
  updateContactEditDetails,
} from './contact-edit-refresh';
import type { CrmRecordDependencies } from './dependencies';
import { crmKeys } from './keys';
import { inputCanIncludeCrmContacts } from './list-refresh';
import { invalidatePipelineRecordQueries } from './pipeline-record-previews';
import { visibilityQueryFilter } from './visibility-refresh';

export type ContactEditDependencies = {
  client: CrmRecordDependencies['client'];
  storage: Pick<CrmRecordDependencies['storage'], 'getCompany' | 'getContact'>;
};

export async function editContact(
  deps: ContactEditDependencies,
  before: CrmContact,
  field: 'email' | 'company',
  save: () => ReturnType<CrmRecordDependencies['storage']['setContactEmail']>
): Promise<CrmContactResponse> {
  const cache = prepareCrmContactEdit();
  return Telemetry.span('crm.contact_edit', async (span) => {
    span.setAttr('crm.record_id', before.id);
    span.setAttr('crm.field', field);
    // A rejected write never mutates local state. Do not trace address values.
    const contact = await span.span('crm.contact_edit.save', () =>
      throwOnErr(save)
    );
    if (!cache.isCurrent()) return contact;
    try {
      // The company name the caches show: the detail's summary when it is of
      // `companyId`, else the cached company when `cached`, else a company
      // read.
      const companyNameOf = async (
        companyId: string | null | undefined,
        detail: Pick<CrmContact, 'companyId' | 'company'>,
        cached: boolean
      ): Promise<string | null> => {
        if (!companyId) return null;
        const summary = contactCompanySummary(detail);
        if (summary?.id === companyId) return summary.name ?? null;
        const company = cached
          ? deps.client.getQueryData<CrmCompanyResponse>(
              crmKeys.company(companyId).queryKey
            )
          : undefined;
        if (company) return company.name ?? null;
        const result = await span.span('crm.contact_edit.company', () =>
          deps.storage.getCompany({ companyId, includeContacts: false })
        );
        return result.isOk() ? (result.value.name ?? null) : null;
      };
      const details = contactEditDetailsFilter(deps.client, before, contact);
      const refresh = async (authoritative: boolean) => {
        if (authoritative) {
          await span.span('crm.contact_edit.reconcile', () =>
            cache.invalidate(contact.id)
          );
          if (!cache.isCurrent()) return;
        }
        const lists = visibilityQueryFilter({
          kind: 'contact',
          id: contact.id,
          hidden: contact.hidden,
        });
        await span.span('crm.contact_edit.refresh', (trace) =>
          Promise.all([
            refreshActiveGraphqlSoupQueries({
              where: inputCanIncludeCrmContacts,
              // Contact lists keep one contact per email. An email or
              // company edit can hand a contact's place to another with its
              // email, which the cache cannot vouch for.
              unmaintainedOnly: false,
              trace,
            }),
            deps.client.invalidateQueries({ predicate: lists }),
            deps.client.invalidateQueries({
              queryKey: crmKeys.quickAccessContacts.queryKey,
            }),
            deps.client.invalidateQueries({
              refetchType: 'active',
              predicate: details,
            }),
            field === 'email' &&
              invalidatePipelineRecordQueries(
                deps.client,
                [contact.id],
                cache.isCurrent
              ),
          ])
        );
        if (!authoritative || !cache.isCurrent()) return;
        // GraphQL lists can lag on a replica. Finish conflict recovery with a
        // primary read and publish it to both caches after those reads settle.
        const key = crmKeys.contact(contact.id).queryKey;
        const snapshot = deps.client.getQueryData<CrmContactResponse>(key);
        const fresh = await span.span('crm.contact_edit.primary', () =>
          throwOnErr(() => deps.storage.getContact({ contactId: contact.id }))
        );
        if (!cache.isCurrent() || deps.client.getQueryData(key) !== snapshot)
          return;
        if (
          !(await span.span('crm.contact_edit.details', () =>
            updateContactEditDetails(
              deps.client,
              snapshot ?? before,
              fresh,
              cache.isCurrent
            )
          ))
        )
          return;
        const companyName = await companyNameOf(fresh.companyId, fresh, false);
        const current = deps.client.getQueryData<CrmContactResponse>(key);
        if (!cache.isCurrent() || !sameContactIdentity(current, fresh)) return;
        await span.span('crm.contact_edit.cache', () =>
          cache.commit(fresh, companyName)
        );
      };
      if (
        !(await span.span('crm.contact_edit.details', () =>
          updateContactEditDetails(
            deps.client,
            before,
            contact,
            cache.isCurrent,
            details
          )
        ))
      ) {
        if (cache.isCurrent()) await refresh(true);
        return contact;
      }
      const companyName = await companyNameOf(contact.companyId, before, true);
      const current = deps.client.getQueryData<CrmContactResponse>(
        crmKeys.contact(contact.id).queryKey
      );
      if (
        !cache.isCurrent() ||
        current?.updatedAt !== contact.updatedAt ||
        !sameContactIdentity(current, contact)
      ) {
        if (cache.isCurrent()) await refresh(true);
        return contact;
      }
      await span.span('crm.contact_edit.cache', () =>
        cache.commit(contact, companyName)
      );
      if (!cache.isCurrent()) return contact;
      // The record already shows the committed edit, so the person can make
      // the next one while the lists that hold the contact read again.
      fireAndForget(refresh(false), 'crm.contact_edit.refresh');
    } catch (error) {
      // The write has committed. A cache/network refresh failure is not a failed save.
      span.run(() => Telemetry.error(error));
    }
    return contact;
  });
}

export function useSetContactEmailMutation(deps: CrmRecordDependencies) {
  return useMutation(
    () => ({
      mutationFn: ({
        contact,
        email,
        change,
      }: {
        contact: CrmContact;
        email: string;
        change: ContactEmailChange;
      }) =>
        editContact(deps, contact, 'email', () => {
          const write = {
            add: deps.storage.addContactEmail,
            remove: deps.storage.removeContactEmail,
            primary: deps.storage.setContactEmail,
          }[change];
          return write({ contactId: contact.id, email });
        }),
    }),
    () => deps.client
  );
}

export function useSetContactCompanyMutation(deps: CrmRecordDependencies) {
  return useMutation(
    () => ({
      mutationFn: ({
        contact,
        companyId,
      }: {
        contact: CrmContact;
        /** Null removes the company. */
        companyId: string | null;
      }) =>
        editContact(deps, contact, 'company', () =>
          companyId
            ? deps.storage.setContactCompany({
                contactId: contact.id,
                companyId,
              })
            : deps.storage.unlinkContactCompany({ contactId: contact.id })
        ),
      // Moving under or out of a private company changes who sees the
      // person, which the edit's response doesn't say.
      onSuccess: (_moved, { contact }) =>
        deps.client.invalidateQueries({
          queryKey: crmKeys.contact(contact.id).queryKey,
        }),
    }),
    () => deps.client
  );
}
