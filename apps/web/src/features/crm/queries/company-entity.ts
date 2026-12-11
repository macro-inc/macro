import type { CrmCompanyEntity } from '@entity';
import type { CrmCompanyResponse } from '@service-storage/generated/schemas/crmCompanyResponse';

export function responseToEntity(
  response: CrmCompanyResponse
): CrmCompanyEntity {
  return {
    type: 'crm_company',
    id: response.id,
    // CrmCompanyEntity.name is a required string; the wire schema's
    // primary-directory `name` is nullable. Fall back to the primary
    // domain (or empty) so consumers don't have to special-case.
    name: response.name ?? response.domains[0]?.domain ?? '',
    // Companies are team-owned, not user-owned; the team id fills the
    // ownerId slot (matching the soup/search mappers in transform-utils).
    ownerId: response.teamId,
    createdAt: response.createdAt,
    updatedAt: response.updatedAt,
    teamId: response.teamId,
    description: response.description ?? undefined,
    iconUrl: response.iconUrl,
    customLogoFileId: response.customLogoFileId,
    emailSync: response.emailSync,
    emailBlocked: response.emailBlocked,
    hidden: response.hidden,
    private: response.private,
    domains: response.domains.map((d) => ({
      id: d.id,
      companyId: d.companyId,
      domain: d.domain,
      createdAt: d.createdAt,
    })),
  };
}
