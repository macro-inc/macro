import { companyDomainOf } from './company';
import type { Pipeline } from './pipeline';

const EMAIL_PATTERN = /^[^\s@]+@([^\s@]+)$/;

/** What a company domain field asks for when its value can't be saved. */
export const COMPANY_DOMAIN_HINT = 'Enter a valid domain like acme.com';

/** A company or contact someone can pick for a pipeline row. */
export type RecordOption = { id: string; name: string; detail: string };

/** The detail worth showing beside a record's name: none when it only repeats the name. */
export const recordDetail = (record: RecordOption) =>
  record.detail.trim().toLowerCase() === record.name.trim().toLowerCase()
    ? ''
    : record.detail;

/** A company a new contact can select; its domain is only a suggestion signal. */
export type DomainCompany = { id: string; domain?: string };

/** Whom a new pipeline row is about: a record that exists, or one created with the row. */
export type RecordChoice =
  | { kind: 'existing'; record: RecordOption }
  | { kind: 'new-company'; name: string; domain: string }
  | { kind: 'new-contact'; name: string; email: string; companyId?: string };

/** A new record seeded from what was searched: a domain or email goes in its field, anything else is the name. */
export function newRecordChoice(
  recordType: Pipeline['recordType'],
  search: string
): RecordChoice {
  const query = search.trim();
  if (recordType === 'company') {
    const domain = companyDomainOf(query);
    if (!domain) return { kind: 'new-company', name: query, domain: '' };
    const label = domain.split('.')[0];
    return {
      kind: 'new-company',
      name: label.charAt(0).toUpperCase() + label.slice(1),
      domain,
    };
  }
  return query.includes('@')
    ? { kind: 'new-contact', name: '', email: query.toLowerCase() }
    : { kind: 'new-contact', name: query, email: '' };
}

/** The company whose domain a contact's email uses. */
export function contactCompany(
  email: string,
  companies: readonly DomainCompany[]
): DomainCompany | undefined {
  const domain = EMAIL_PATTERN.exec(email.trim().toLowerCase())?.[1];
  return domain
    ? companies.find((company) => company.domain?.toLowerCase() === domain)
    : undefined;
}

/** The part of a new record a problem is about. */
export type RecordField = 'name' | 'domain' | 'email' | 'company';

/** What stops a record from being saved, and the field that shows it. */
export type RecordChoiceProblem = { field: RecordField; message: string };

/** Why the record cannot be saved as entered, or nothing when it can. */
export function recordChoiceProblem(
  choice: RecordChoice,
  companies: readonly DomainCompany[]
): RecordChoiceProblem | undefined {
  if (choice.kind === 'existing') return undefined;
  if (!choice.name.trim())
    return {
      field: 'name',
      message:
        choice.kind === 'new-company' ? 'Enter a company name' : 'Enter a name',
    };
  if (choice.kind === 'new-company')
    return !choice.domain.trim() || companyDomainOf(choice.domain)
      ? undefined
      : { field: 'domain', message: COMPANY_DOMAIN_HINT };
  const email = choice.email.trim();
  const domain = EMAIL_PATTERN.exec(email)?.[1];
  if (!domain)
    return { field: 'email', message: 'Enter an email like jane@example.com' };
  const company = choice.companyId
    ? companies.find((company) => company.id === choice.companyId)
    : undefined;
  return company
    ? undefined
    : { field: 'company', message: 'Choose a company for this contact' };
}
