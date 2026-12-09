import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { PropertyApiValues } from '@property/types';
import type { TaskComposerContext } from '../task-composer/core/context';
import type { CrmTaskRecord } from './core/record';

const reference = (
  entityId: string,
  entityType: 'COMPANY' | 'CONTACT'
): PropertyApiValues => ({
  valueType: 'ENTITY',
  refs: [{ entity_id: entityId, entity_type: entityType }],
});

/**
 * The Companies and Contacts values an item created from a record starts
 * with: the record, and for a contact its company too.
 */
export function crmRecordPropertyValues(
  record?: CrmTaskRecord
): Record<string, PropertyApiValues> {
  const values: Record<string, PropertyApiValues> = {};
  if (record?.type === 'company') {
    values[SYSTEM_PROPERTY_IDS.COMPANIES] = reference(record.id, 'COMPANY');
  } else if (record?.type === 'contact') {
    values[SYSTEM_PROPERTY_IDS.CONTACTS] = reference(record.id, 'CONTACT');
    if (record.companyId) {
      values[SYSTEM_PROPERTY_IDS.COMPANIES] = reference(
        record.companyId,
        'COMPANY'
      );
    }
  }
  return values;
}

/** CRM owns its composer preset; the shared composer has no CRM-specific behavior. */
export function crmTaskComposerContext(
  record?: CrmTaskRecord
): TaskComposerContext {
  return {
    key: record ? `crm:${record.type}:${record.id}` : 'crm',
    initialPropertyValues: crmRecordPropertyValues(record),
  };
}

/**
 * The record's preset with one the Tasks list asks for on top, such as a
 * subtask's Parent task. The key names both, so each keeps its own draft.
 */
export function crmRecordTaskComposerContext(
  record: CrmTaskRecord,
  requested?: TaskComposerContext
): TaskComposerContext {
  const recordContext = crmTaskComposerContext(record);
  if (!requested) return recordContext;

  return {
    ...requested,
    key: `${recordContext.key}:${requested.key}`,
    initialPropertyValues: {
      ...recordContext.initialPropertyValues,
      ...requested.initialPropertyValues,
    },
  };
}
