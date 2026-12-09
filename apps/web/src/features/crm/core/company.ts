/** Adding a company domain, or removing one. */
export type CompanyDomainChange = 'add' | 'remove';

/** The website a company domain names, as its Open and Copy link use it. */
export function companyWebsiteUrl(domain: string): string {
  return `https://${domain}`;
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
