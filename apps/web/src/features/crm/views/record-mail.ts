import type { CrmCompanyEntity } from '@entity';
import { type Accessor, createMemo } from 'solid-js';
import type { ItemListSource } from '../context/crm-sources';
import {
  type CrmContact,
  contactArchived,
  contactEmails,
} from '../core/contact';
import {
  type CompanyRecordScope,
  type ContactRecordScope,
  sameRecordScope,
} from '../core/record';
import { useCompanyQuery } from './use-crm';

/** Why a record's team mail isn't read. */
export type RecordMailBlock = 'archived' | 'syncOff';

/**
 * The record scope to read a person's mail by (addresses + property links).
 * The server refuses the mail of an archived person and of one whose company
 * has email sync off, which a company restore leaves off, so neither is read.
 * The contact detail doesn't carry the company's sync, so the mail waits for
 * the company's own read.
 */
export function useContactMail(contact: Accessor<CrmContact | undefined>) {
  const parent = useCompanyQuery(() => contact()?.companyId ?? '');
  const block = (): RecordMailBlock | undefined => {
    const current = contact();
    if (!current) return;
    if (contactArchived(current)) return 'archived';
    const company = parent.company();
    if (company?.hidden) return 'archived';
    if (company?.emailSync === false) return 'syncOff';
  };
  const checking = () => {
    const current = contact();
    return (
      !!current?.companyId &&
      !contactArchived(current) &&
      parent.query.isLoading
    );
  };
  const scope = createMemo<ContactRecordScope | undefined>(
    () => {
      const current = contact();
      return current && !block() && !checking()
        ? {
            type: 'contact',
            id: current.id,
            emails: contactEmails(current),
            companyId: current.companyId,
          }
        : undefined;
    },
    undefined,
    { equals: sameRecordScope }
  );
  return { block, checking, scope };
}

/** The record scope to read a company's mail by; see `useContactMail`. */
export function useCompanyMail(
  company: Accessor<CrmCompanyEntity | undefined>
) {
  const block = (): RecordMailBlock | undefined => {
    const current = company();
    if (!current) return;
    if (current.hidden) return 'archived';
    if (current.emailSync === false) return 'syncOff';
  };
  const scope = createMemo<CompanyRecordScope | undefined>(
    () => {
      const current = company();
      return current && !block()
        ? {
            type: 'company',
            id: current.id,
            domains: current.domains.map((domain) => domain.domain),
          }
        : undefined;
    },
    undefined,
    { equals: sameRecordScope }
  );
  return { block, scope };
}

/**
 * `source` while the record's mail is read, else an empty, disabled list: a
 * list whose read turns off in place keeps showing its last input's rows.
 */
export function readableMail(
  source: ItemListSource,
  block: () => RecordMailBlock | undefined
): ItemListSource {
  return {
    get isPending() {
      return block() ? true : source.isPending;
    },
    get isEnabled() {
      return !block() && source.isEnabled;
    },
    get isLoading() {
      return !block() && source.isLoading;
    },
    get data() {
      return block() ? undefined : source.data;
    },
    get hasNextPage() {
      return !block() && source.hasNextPage;
    },
    get isFetchingNextPage() {
      return !block() && source.isFetchingNextPage;
    },
    get isError() {
      return !block() && source.isError;
    },
    get isFetchNextPageError() {
      return !block() && source.isFetchNextPageError;
    },
    fetchNextPage: () => source.fetchNextPage(),
    refetch: () => source.refetch(),
  };
}
