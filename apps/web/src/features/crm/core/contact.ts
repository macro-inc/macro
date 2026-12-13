import { Result } from 'neverthrow';
import type { RecordPrivacy } from './record-privacy';

/** CRM contact values, independent of the transport schema. */
export type CrmPhone = { phone: string; formatted: string };

/** A person to create: only the name is required. */
export type NewContact = {
  companyId?: string;
  name: string;
  email?: string;
  /** Team when omitted. */
  visibility?: RecordPrivacy;
  role?: string;
  linkedinUrl?: string;
  /** Numbers with their country codes, such as +12025550143. */
  phones?: string[];
};

export type CrmContact = {
  /** Omitted by older servers that do not support phone editing. */
  phones?: CrmPhone[];
  id: string;
  /** Absent for a contact without a company. */
  companyId?: string | null;
  name?: string | null;
  /** The primary address; absent for a contact added by name alone. */
  email?: string | null;
  /**
   * The LinkedIn profile, `https://www.linkedin.com/in/<slug>`; null when
   * unset. Older servers omit it, and the link can't be set there.
   */
  linkedinUrl?: string | null;
  /**
   * The person's role at their company, such as Owner; null when unset.
   * Older servers omit it, and the role can't be set there.
   */
  role?: string | null;
  /** Every address, primary first; absent until the contact detail is loaded. */
  emails?: string[];
  /** Server classification; absent until the contact detail is loaded. */
  personalEmail?: boolean;
  /** Whether an address on the company's domain ties the contact to it. */
  companyDomain?: boolean;
  /** The addresses on the company's domain; the last one cannot be removed. */
  companyDomainEmails?: string[];
  /**
   * The company's name and visibility, sent with the contact detail. Older
   * servers and mutation responses omit it; read it through
   * `contactCompanySummary`, which also drops a summary of a former company.
   */
  company?: CrmContactCompany | null;
  hidden: boolean;
  /**
   * Whether only its owner, the viewer, sees the person, on their own or
   * under a private company. Older servers and mutation responses omit it.
   */
  private?: boolean;
  /**
   * Whether the person is private on their own, apart from their company;
   * one private only through their company is the team's again once they
   * leave it. Older servers and mutation responses omit it.
   */
  ownPrivate?: boolean;
  firstInteraction: string;
  lastInteraction: string;
  createdAt: string;
  updatedAt: string;
};

/** What a contact detail says about its company. */
export type CrmContactCompany = {
  id: string;
  name?: string | null;
  /** The oldest domain, shown when the company has no name. */
  domain?: string | null;
  hidden: boolean;
  /** Whether only its owner, the viewer, sees the company; older servers omit it. */
  private?: boolean;
};

/** The company name a contact shows, as the company read would show it. */
export function contactCompanyName(company: CrmContactCompany): string {
  return company.name ?? company.domain ?? '';
}

/**
 * The contact's company summary, when the contact carries one for its
 * current company. Undefined means the company itself has to be read.
 */
export function contactCompanySummary(
  contact: Pick<CrmContact, 'companyId' | 'company'> | undefined
): CrmContactCompany | undefined {
  const company = contact?.company;
  if (!company || !contact.companyId || company.id !== contact.companyId)
    return undefined;
  return company;
}

/**
 * The line under a person's name in a narrow list row, which tells people with
 * the same name apart: their company, else an address the name doesn't
 * already show. A person titled by their address doesn't get their company
 * when it is only named by that address's domain.
 */
export function contactRowDetail(contact: {
  name?: string | null;
  email?: string | null;
  companyName?: string | null;
}): string | undefined {
  const title = (contact.name || contact.email || '').trim().toLowerCase();
  const email = contact.email?.trim();
  const titleDomain =
    email && email.toLowerCase() === title
      ? title.slice(title.lastIndexOf('@') + 1)
      : undefined;
  const company = contact.companyName?.trim();
  const companyKey = company?.toLowerCase();
  if (company && companyKey !== title && companyKey !== titleDomain)
    return company;
  if (email && email.toLowerCase() !== title) return email;
  return undefined;
}

/** Whether the contact is archived, by itself or with its company. */
export function contactArchived(
  contact: Pick<CrmContact, 'hidden' | 'companyId' | 'company'>
): boolean {
  return contact.hidden || !!contactCompanySummary(contact)?.hidden;
}

/** What an email edit does with the address it names. */
export type ContactEmailChange = 'add' | 'remove' | 'primary';

/**
 * Returns `values` with `primary` first, preserving the relative order of the
 * rest. Returns the same array when `primary` is already first or absent.
 */
export function orderPrimaryFirst(
  values: string[],
  primary: string | null | undefined
): string[] {
  if (!primary || values.length <= 1) return values;
  const index = values.indexOf(primary);
  if (index <= 0) return values;
  return [values[index], ...values.slice(0, index), ...values.slice(index + 1)];
}

/** Every address of a contact, primary first, whichever source loaded it. */
export function contactEmails(
  contact: Pick<CrmContact, 'email' | 'emails'>
): string[] {
  if (contact.emails) return orderPrimaryFirst(contact.emails, contact.email);
  return contact.email ? [contact.email] : [];
}

/**
 * Who an email to a company's team goes to: each person's primary address
 * once, trimmed, skipping people without one.
 */
export function teamEmailRecipients(
  people: readonly Pick<CrmContact, 'email'>[]
): string[] {
  const addresses = people
    .map((person) => person.email?.trim() ?? '')
    .filter((email) => email.length > 0);
  return [...new Set(addresses)];
}

const decodeSlug = Result.fromThrowable(decodeURIComponent);

/** How a LinkedIn profile link reads on screen: `linkedin.com/in/<slug>`. */
export function linkedinLinkLabel(url: string): string {
  const label = url.replace(/^https?:\/\/(www\.)?/, '').replace(/\/$/, '');
  return decodeSlug(label).unwrapOr(label);
}

/** The longest LinkedIn link the server accepts, as typed. */
export const LINKEDIN_URL_MAX_CHARS = 2048;

const parseUrl = Result.fromThrowable((text: string) => new URL(text));

/**
 * A LinkedIn profile link as the server stores it
 * (`https://www.linkedin.com/in/<slug>`), or undefined for one it refuses.
 * Mirrors `linkedin_profile_url` in `crates/databases/crm/core`: the scheme is
 * optional, any linkedin.com subdomain works, and what follows the slug is
 * dropped.
 */
export function linkedinProfileUrl(raw: string): string | undefined {
  const text = raw.trim();
  if (!text || [...text].length > LINKEDIN_URL_MAX_CHARS) return undefined;
  const separator = text.indexOf('://');
  const hasScheme =
    separator > 0 && /^[A-Za-z][A-Za-z0-9+.-]*$/.test(text.slice(0, separator));
  const url = parseUrl(hasScheme ? text : `https://${text}`).unwrapOr(
    undefined
  );
  if (
    !url ||
    (url.protocol !== 'http:' && url.protocol !== 'https:') ||
    url.username ||
    url.password
  ) {
    return undefined;
  }
  const host = url.hostname;
  if (host !== 'linkedin.com' && !host.endsWith('.linkedin.com')) {
    return undefined;
  }
  const [kind, slug] = url.pathname.slice(1).split('/');
  if (kind?.toLowerCase() !== 'in' || !slug) return undefined;
  return `https://www.linkedin.com/in/${slug}`;
}

/** The most characters a contact's role holds; the server refuses more. */
export const CONTACT_ROLE_MAX_CHARS = 100;

/** A role as the server stores it: trimmed, each run of whitespace one space. */
export function contactRoleText(raw: string): string {
  return raw.split(/\s+/).filter(Boolean).join(' ');
}

/**
 * Pastes `pasted` over `value`'s selection without passing `max` UTF-16 units,
 * the length a field's `maxLength` counts. `cut` says whether text was left out.
 */
export function pasteWithinLimit(
  value: string,
  selection: { start: number; end: number },
  pasted: string,
  max: number
): { value: string; caret: number; cut: boolean } {
  const before = value.slice(0, selection.start);
  const after = value.slice(selection.end);
  const text = pasted.replace(/[\r\n]+/g, ' ');
  let inserted = text.slice(0, Math.max(0, max - before.length - after.length));
  if (/[\uD800-\uDBFF]$/.test(inserted)) inserted = inserted.slice(0, -1);
  return {
    value: before + inserted + after,
    caret: before.length + inserted.length,
    cut: inserted.length < text.length,
  };
}

export type ContactCardDestination =
  | { kind: 'contact'; id: string }
  | { kind: 'linkedin'; url: string }
  | { kind: 'phone'; phone: string; url: string; formatted: string };

/** Loaded contact data must stop exposing destinations as soon as CRM access is revoked. */
export function contactCardDestinations(
  contact: Pick<CrmContact, 'id' | 'linkedinUrl' | 'phones'> | null | undefined,
  allowed: boolean
): ContactCardDestination[] {
  if (!allowed || !contact) return [];
  const destinations: ContactCardDestination[] = [
    { kind: 'contact', id: contact.id },
  ];
  if (contact.linkedinUrl)
    destinations.push({ kind: 'linkedin', url: contact.linkedinUrl });
  for (const phone of contact.phones ?? [])
    destinations.push({
      kind: 'phone',
      phone: phone.phone,
      url: `tel:${phone.phone}`,
      formatted: phone.formatted,
    });
  return destinations;
}
