import { useCanUseCrm } from '@app/features/crm/can-use-crm';
import {
  buildStartDateDefaultProperty,
  buildTaskCrmDefaultProperties,
  buildTaskProjectDefaultProperty,
} from '@entity/extractors-property';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { Property } from '@property/types';
import type { Accessor } from 'solid-js';

/** Companies and Contacts lead a task's list rows, so setting one doesn't move its row. */
export const TASK_CRM_PROPERTY_ORDER: readonly string[] = [
  SYSTEM_PROPERTY_IDS.COMPANIES,
  SYSTEM_PROPERTY_IDS.CONTACTS,
];

/**
 * The rows a task's Properties panel shows before they hold a value: Project,
 * Start Date when start dates are on, and Companies and Contacts for people
 * who can use CRM, the audience of the composer's Customer / Contact pill.
 */
export function useTaskDefaultProperties(
  withStartDate: Accessor<boolean>
): Accessor<Property[]> {
  const canUseCrm = useCanUseCrm();
  return () => [
    buildTaskProjectDefaultProperty(),
    ...(withStartDate() ? [buildStartDateDefaultProperty()] : []),
    ...(canUseCrm() ? buildTaskCrmDefaultProperties() : []),
  ];
}
