import type { RecordPrivacy } from './record-privacy';

/** Adding a company domain, or removing one. */
export type CompanyDomainChange = 'add' | 'remove';

/** A company to create. */
export type NewCompany = {
  name: string;
  domain?: string;
  /** Team when omitted. */
  visibility?: RecordPrivacy;
};

const COMPANY_DOMAIN = /^(?:[a-z0-9](?:[a-z0-9-]*[a-z0-9])?\.)+[a-z]{2,}$/;
/** The longest domain the server keeps. */
export const MAX_COMPANY_DOMAIN_LENGTH = 253;

/** Characters no domain, website address or email address holds: spaces, controls, invisible formatting, double quotes (straight or curly), angle brackets and backslashes. */
const NOT_IN_A_DOMAIN_ENTRY = /[\s\p{Cc}\p{Cf}"\u201C\u201D<>\\]/gu;

/** A domain field's typed value without what it can never hold. */
export function companyDomainTyped(value: string): string {
  return value.replace(NOT_IN_A_DOMAIN_ENTRY, '');
}

/** The host a domain, website address or email address names: "https://www.Acme.com/about" → "acme.com". */
function companyDomainHost(value: string): string {
  return value
    .replace(/[\u200B-\u200D\u2060\uFEFF]/g, '')
    .trim()
    .toLowerCase()
    .replace(/^[a-z][a-z0-9+.-]*:\/\//, '')
    .replace(/^[^@/]*@/, '')
    .replace(/^www\./, '')
    .split(/[/?#:]/)[0]
    .replace(/\.$/, '');
}

/** The bare company domain in a domain, website address or email address, if it names one. */
export function companyDomainOf(value: string): string | undefined {
  const host = companyDomainHost(value);
  return host.length <= MAX_COMPANY_DOMAIN_LENGTH && COMPANY_DOMAIN.test(host)
    ? host
    : undefined;
}

/**
 * Why a typed company domain can't be saved yet: `unfinished` while more
 * typing could still make it a domain ("acme", "acme.c"), `invalid` once it
 * has something no domain has. Nothing when it's empty or names a domain.
 */
export function companyDomainProblem(
  value: string
): 'unfinished' | 'invalid' | undefined {
  if (!value.trim() || companyDomainOf(value)) return undefined;
  const host = companyDomainHost(value);
  return host.length > MAX_COMPANY_DOMAIN_LENGTH ||
    /[^a-z0-9.-]|^[.-]|\.\.|\.-|-\./.test(host)
    ? 'invalid'
    : 'unfinished';
}

/** A new company refused for its domain; `holder` names the company that has it when the person can see it. */
export class CompanyDomainTakenError extends Error {
  constructor(readonly holder: string | undefined) {
    super('Another company already has this domain');
    this.name = 'CompanyDomainTakenError';
  }
}

/** The website a company domain names, as its Open and Copy link use it. */
export function companyWebsiteUrl(domain: string): string {
  return `https://${domain}`;
}

/**
 * The line under a company's name in a narrow list row: its primary domain,
 * unless the name already is that domain.
 */
export function companyRowDetail(company: {
  name?: string | null;
  domains: readonly { domain: string }[];
}): string | undefined {
  const domain = company.domains[0]?.domain.trim();
  if (!domain) return undefined;
  return domain.toLowerCase() === company.name?.trim().toLowerCase()
    ? undefined
    : domain;
}

/** Values consumed by company detail surfaces. */
export type CrmCompany = {
  type: 'crm_company';
  id: string;
  name: string;
  ownerId: string;
  teamId: string;
  description?: string;
  hidden: boolean;
  emailSync?: boolean;
  createdAt?: string | Date | null;
  updatedAt?: string | Date | null;
  domains: {
    id: string;
    companyId: string;
    domain: string;
    createdAt?: string | Date | null;
  }[];
};
