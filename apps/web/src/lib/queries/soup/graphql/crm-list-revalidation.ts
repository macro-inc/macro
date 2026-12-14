import type { SoupUpdatesSubscription } from '@service-storage/graphql/generated/graphql';
import { refreshActiveGraphqlSoupQueries } from './active-queries';
import type {
  CrmCompanyPatch,
  CrmContactPatch,
} from './crm-record-revalidation';
import { graphqlExprExcludes, soupInputFilters } from './input-readers';

const NIL_UUID = '00000000-0000-0000-0000-000000000000';

/** A pass starts at least this long after the one before it, so a stream of
 * patches (an import's rows) reads each list at most once in that time, while
 * a lone patch reads at once. */
export const CRM_LIST_PASS_INTERVAL_MS = 5_000;

/** How far a record's last change may trail its create for the record to
 * count as new: the writes a create or an import makes along with it. */
const NEW_RECORD_WINDOW_MS = 60_000;

type SoupPatch = SoupUpdatesSubscription['soupUpdates'][number];

function contains(field: string | null | undefined, text: string): boolean {
  return (field ?? '').toLowerCase().includes(text);
}

/** The CRM listing's person search: the trimmed text, case-insensitively,
 * anywhere in their name, primary email or role. */
function contactFound(search: string, contact: CrmContactPatch): boolean {
  const text = search.trim().toLowerCase();
  return (
    contains(contact.crmContactName, text) ||
    contains(contact.contactEmail, text) ||
    contains(contact.contactRole, text)
  );
}

/** The text the server's Companies search matches (`company_search_text`): a
 * website address typed in full narrows to its host. A path or query is cut
 * only from text that reads as an address (a scheme, a leading `www.`, or a
 * dotted first word), so `Acme / Partners` stays as typed. */
function companySearchText(raw: string): string {
  let text = raw.trim();
  let address = false;
  const schemeEnd = text.indexOf('://');
  if (schemeEnd > 0 && /^[a-z][a-z0-9+.-]*$/i.test(text.slice(0, schemeEnd))) {
    text = text.slice(schemeEnd + 3);
    address = true;
  }
  if (text.slice(0, 4).toLowerCase() === 'www.') {
    text = text.slice(4);
    address = true;
  }
  const host = text.split(/[/?#]/)[0];
  if (
    host.length < text.length &&
    (address || (host.includes('.') && !/\s/.test(host)))
  ) {
    text = host;
  }
  return text.trim();
}

/** The CRM listing's company search: that text, case-insensitively, anywhere in
 * its name or a domain. A secondary domain's directory name, which the patch
 * doesn't carry, waits for the list's next read. */
function companyFound(search: string, company: CrmCompanyPatch): boolean {
  const text = companySearchText(search).toLowerCase();
  return (
    contains(company.crmCompanyName, text) ||
    company.domains.some((domain) => contains(domain, text))
  );
}

/** Whether the patch is about a record its create just made, not a later
 * change to it (an edit, its email activity). A company's `updatedAt` is its
 * last interaction, a person's the row's last write; a create's comes with it
 * or before it, an import's being the source's last activity. Times it can't
 * read count as new, so a list reads again rather than miss a create. */
function isNew(record: { createdAt: string; updatedAt: string }): boolean {
  const sinceCreate =
    Date.parse(record.updatedAt) - Date.parse(record.createdAt);
  return !(sinceCreate > NEW_RECORD_WINDOW_MS);
}

type ListedRecord = { hidden: boolean; createdAt: string; updatedAt: string };

/** Whether a list filtering the record's kind by `expr` could show it: its
 * archived or active filter matches the record's (its company's archive
 * included), no nil ID excludes the kind, and either every search it requires
 * finds the record or, with no search, the record is new. An unsearched list
 * (A to Z) shows only so many rows, so it isn't read again for each older
 * record a teammate or email sync changes. A search under `or` or `not` is not
 * read: it counts as finding the record but not as requiring a search. A
 * general Soup list that leaves the kind unfiltered isn't read again. */
function filterCouldShow(
  expr: unknown,
  record: ListedRecord,
  found: (search: string) => boolean
) {
  if (expr == null) return false;
  const excluded = graphqlExprExcludes(
    expr,
    (literal) =>
      literal.id === NIL_UUID ||
      (typeof literal.hidden === 'boolean' &&
        literal.hidden !== record.hidden) ||
      (typeof literal.search === 'string' && !found(literal.search))
  );
  if (excluded) return false;
  const searched = graphqlExprExcludes(
    expr,
    (literal) => typeof literal.search === 'string'
  );
  return searched || isNew(record);
}

function contactCouldShow(input: unknown, contact: CrmContactPatch) {
  return filterCouldShow(
    soupInputFilters(input)?.crmContactFilter,
    contact,
    (search) => contactFound(search, contact)
  );
}

function companyCouldShow(input: unknown, company: CrmCompanyPatch) {
  return filterCouldShow(
    soupInputFilters(input)?.crmCompanyFilter,
    company,
    (search) => companyFound(search, company)
  );
}

type PendingRecords = {
  contacts: CrmContactPatch[];
  companies: CrmCompanyPatch[];
};

let pending: { records: PendingRecords; pass: Promise<void> } | undefined;
let lastPassAt = Number.NEGATIVE_INFINITY;

/**
 * Keeps unmaintained CRM lists (a search, A to Z) current with people and
 * companies another device created or changed. The cache maintains the other
 * lists from the patch itself. A list reads again only for a record it doesn't
 * show yet and could (its archived filter matches; its search finds it, or
 * with no search it is new), so patches about unrelated records, and an
 * unsearched list's patches about older ones, read nothing. Patches arriving while a pass
 * waits join it: a lone patch reads at once, and a stream of them (an import)
 * starts a pass at most every {@link CRM_LIST_PASS_INTERVAL_MS}, each list
 * keeping one read in flight (`refreshActiveGraphqlSoupQueries`).
 */
export function revalidateCrmListsForSoupUpdates(
  patches: readonly SoupPatch[]
): Promise<void> {
  const contacts: CrmContactPatch[] = [];
  const companies: CrmCompanyPatch[] = [];
  for (const patch of patches) {
    if (patch.__typename !== 'SoupUpdated') continue;
    if (patch.item.__typename === 'GraphqlSoupCrmContact')
      contacts.push(patch.item);
    if (patch.item.__typename === 'GraphqlSoupCrmCompany')
      companies.push(patch.item);
  }
  if (contacts.length === 0 && companies.length === 0) return Promise.resolve();
  if (pending) {
    pending.records.contacts.push(...contacts);
    pending.records.companies.push(...companies);
    return pending.pass;
  }
  const records = { contacts, companies };
  const delay = lastPassAt + CRM_LIST_PASS_INTERVAL_MS - Date.now();
  const pass = (
    delay > 0
      ? new Promise<void>((resolve) => setTimeout(resolve, delay))
      : Promise.resolve()
  ).then(() => {
    pending = undefined;
    lastPassAt = Date.now();
    return readListsThatCouldShow(records);
  });
  pending = { records, pass };
  return pass;
}

async function readListsThatCouldShow({
  contacts,
  companies,
}: PendingRecords): Promise<void> {
  await refreshActiveGraphqlSoupQueries({
    where: (input, query) =>
      contacts.some(
        (contact) =>
          query.holds?.(`${contact.__typename}:${contact.id}`) !== true &&
          contactCouldShow(input, contact)
      ) ||
      companies.some(
        (company) =>
          query.holds?.(`${company.__typename}:${company.id}`) !== true &&
          companyCouldShow(input, company)
      ),
    unmaintainedOnly: true,
  });
}
