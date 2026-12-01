import { buildCrmRecordDefaultProperties } from '@entity/extractors-property';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { Property } from '@property/types';
import type { Accessor } from 'solid-js';
import { useCanUseCrm } from './can-use-crm';

/** Companies and Contacts lead an item's list rows, so setting one doesn't move its row. */
export const CRM_RECORD_PROPERTY_ORDER: readonly string[] = [
  SYSTEM_PROPERTY_IDS.COMPANIES,
  SYSTEM_PROPERTY_IDS.CONTACTS,
];

/**
 * Empty Companies and Contacts rows for the Properties panel of an item that
 * links to CRM records (a task, a project), for people who can use CRM.
 */
export function useCrmRecordDefaultProperties(): Accessor<Property[]> {
  const canUseCrm = useCanUseCrm();
  return () => (canUseCrm() ? buildCrmRecordDefaultProperties() : []);
}
