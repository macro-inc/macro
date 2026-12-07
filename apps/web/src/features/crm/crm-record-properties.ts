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
 * The Companies and Contacts rows in the Properties panel of an item that
 * links to CRM records (a task, a project).
 */
export type CrmRecordRows = {
  /** Their empty rows, for people who can use CRM. */
  defaults: Accessor<Property[]>;
  /**
   * Both definitions, set or not, for everyone else: they can neither read
   * the records nor pick one. The values stay stored.
   */
  hiddenDefinitionIds: Accessor<readonly string[]>;
};

export function useCrmRecordRows(): CrmRecordRows {
  const canUseCrm = useCanUseCrm();
  return {
    defaults: () => (canUseCrm() ? buildCrmRecordDefaultProperties() : []),
    hiddenDefinitionIds: () => (canUseCrm() ? [] : CRM_RECORD_PROPERTY_ORDER),
  };
}

/**
 * Spread onto the Properties panel of an item that can hold Companies or
 * Contacts but shows no rows for them until set (a file): for people who
 * can't use CRM, it leaves them out, set or not, and out of Add property.
 */
export function useCrmRecordHiddenRows(): {
  readonly hidePropertyDefinitionIds: readonly string[];
  addPropertyHiddenDefinitionIds: Accessor<string[]>;
} {
  const rows = useCrmRecordRows();
  return {
    get hidePropertyDefinitionIds() {
      return rows.hiddenDefinitionIds();
    },
    addPropertyHiddenDefinitionIds: () => [...rows.hiddenDefinitionIds()],
  };
}
