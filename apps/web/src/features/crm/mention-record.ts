import { throwOnErr } from '@core/util/result';
import type { storageServiceClient } from '@service-storage/client';
import { validate as isUuid } from 'uuid';
import type { CrmRecordTarget } from './core/record';

/** What a contact chip (`<m-contact-mention>`) knows about its record. */
export type CrmContactMention = {
  contactId: string;
  emailOrDomain: string;
  isCompany: boolean;
};

type MentionLookup = Pick<
  typeof storageServiceClient,
  'getContactByEmail' | 'getCompanyByDomain'
>;

/** The record a chip names by its CRM id. */
export function crmMentionRecord(
  mention: CrmContactMention
): CrmRecordTarget | undefined {
  if (!isUuid(mention.contactId)) return;
  return {
    type: mention.isCompany ? 'company' : 'contact',
    id: mention.contactId,
  };
}

/**
 * Chips written before contacts had CRM ids carry the person's address (or
 * the company's `@domain`) in place of an id, which only a lookup resolves.
 */
export async function findCrmMentionRecord(
  mention: CrmContactMention,
  storage: MentionLookup
): Promise<CrmRecordTarget | undefined> {
  const byId = crmMentionRecord(mention);
  if (byId) return byId;
  const address = mention.emailOrDomain.trim();
  if (!address) return;
  if (mention.isCompany) {
    const { company } = await throwOnErr(() =>
      storage.getCompanyByDomain({ domain: address.replace(/^@/, '') })
    );
    return company ? { type: 'company', id: company.id } : undefined;
  }
  const { contact } = await throwOnErr(() =>
    storage.getContactByEmail({ email: address })
  );
  return contact ? { type: 'contact', id: contact.id } : undefined;
}
