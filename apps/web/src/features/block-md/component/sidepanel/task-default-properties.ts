import { useCrmRecordDefaultProperties } from '@app/features/crm/crm-record-properties';
import {
  buildStartDateDefaultProperty,
  buildTaskProjectDefaultProperty,
} from '@entity/extractors-property';
import type { Property } from '@property/types';
import type { Accessor } from 'solid-js';

/**
 * The rows a task's Properties panel shows before they hold a value: Project,
 * Start Date when start dates are on, and Companies and Contacts for people
 * who can use CRM, the audience of the composer's Customer / Contact pill.
 */
export function useTaskDefaultProperties(
  withStartDate: Accessor<boolean>
): Accessor<Property[]> {
  const crmRecordProperties = useCrmRecordDefaultProperties();
  return () => [
    buildTaskProjectDefaultProperty(),
    ...(withStartDate() ? [buildStartDateDefaultProperty()] : []),
    ...crmRecordProperties(),
  ];
}
