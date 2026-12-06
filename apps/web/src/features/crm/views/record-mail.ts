import type { CrmCompanyEntity } from '@entity';
import { type Accessor, createMemo } from 'solid-js';
import type { ItemListSource } from '../context/crm-sources';
import {
  type CrmContact,
  contactArchived,
  contactEmails,
} from '../core/contact';
import { useCompanyQuery } from './use-crm';

/** Why a record's team mail isn't read. */
export type RecordMailBlock = 'archived' | 'syncOff';

const sameList = (left: string[], right: string[]) =>
  left.join('\n') === right.join('\n');

/**
 * The addresses to read a person's team mail by. The server refuses the mail
 * of an archived person and of one whose company has email sync off, which a
 * company restore leaves off, so neither is read. The contact detail doesn't
 * carry the company's sync, so the mail waits for the company's own read.
 */
export function useContactMail(contact: Accessor<CrmContact | undefined>) {
  const parent = useCompanyQuery(() => contact()?.companyId ?? '');
  const block = (): RecordMailBlock | undefined => {
    const current = contact();
    if (!current || contactEmails(current).length === 0) return;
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
  const addresses = createMemo(
    () => {
      const current = contact();
      return current && !block() && !checking() ? contactEmails(current) : [];
    },
    [],
    { equals: sameList }
  );
  return { block, checking, addresses };
}

/** The domains to read a company's team mail by; see `useContactMail`. */
export function useCompanyMail(
  company: Accessor<CrmCompanyEntity | undefined>
) {
  const block = (): RecordMailBlock | undefined => {
    const current = company();
    if (!current || current.domains.length === 0) return;
    if (current.hidden) return 'archived';
    if (current.emailSync === false) return 'syncOff';
  };
  const domains = createMemo(
    () => {
      const current = company();
      return current && !block()
        ? current.domains.map((domain) => domain.domain)
        : [];
    },
    [],
    { equals: sameList }
  );
  return { block, domains };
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
