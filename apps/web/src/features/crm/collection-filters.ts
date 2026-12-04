import type { EntityData } from '@entity';
import { config } from '../next-soup/filters/configs/base';
import { defineQueryFilters } from '../next-soup/filters/filter-store/compile';
import { isRecentlyActive } from './core/navigation';

export const companyRecentlyActiveFilter = config({
  id: 'company-recently-active',
  predicate: (entity) =>
    entity.type === 'crm_company' && isRecentlyActive(entity.updatedAt),
  query: {},
});

function crmCompanyPredicate(entity: EntityData): boolean {
  return entity.type === 'crm_company';
}
function crmCompanyActivePredicate(entity: EntityData): boolean {
  return entity.type === 'crm_company' && !entity.hidden;
}
function crmCompanyHiddenPredicate(entity: EntityData): boolean {
  return entity.type === 'crm_company' && entity.hidden;
}
function crmContactActivePredicate(entity: EntityData): boolean {
  return entity.type === 'crm_contact' && !entity.hidden;
}

export const crmCompanyFilter = config({
  id: 'crm-company',
  predicate: crmCompanyPredicate,
  query: defineQueryFilters({}, { skipTargets: ['ccf'] }),
});
export const crmCompanyActiveFilter = config({
  id: 'crm-company-active',
  predicate: crmCompanyActivePredicate,
  query: defineQueryFilters(
    { include: { crmCompanyHidden: false } },
    { skipTargets: ['ccf'] }
  ),
});
export const crmCompanyHiddenFilter = config({
  id: 'crm-company-hidden',
  predicate: crmCompanyHiddenPredicate,
  query: defineQueryFilters(
    { include: { crmCompanyHidden: true } },
    { skipTargets: ['ccf'] }
  ),
});
export const crmContactActiveFilter = config({
  id: 'crm-contact-active',
  predicate: crmContactActivePredicate,
  query: defineQueryFilters(
    { include: { crmContactHidden: false } },
    { skipTargets: ['crmf'] }
  ),
});

/** Effective hidden includes contacts whose company is hidden. */
export const crmContactHiddenFilter = config({
  id: 'crm-contact-hidden',
  predicate: (entity, ctx) =>
    entity.type === 'crm_contact' &&
    entity.hidden &&
    !!ctx.crmRemovedPeopleTeamId &&
    entity.teamId === ctx.crmRemovedPeopleTeamId,
  query: defineQueryFilters(
    { include: { crmContactHidden: true } },
    { skipTargets: ['crmf'] }
  ),
});
