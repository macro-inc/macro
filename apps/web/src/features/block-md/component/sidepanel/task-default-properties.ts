import {
  buildStartDateDefaultProperty,
  buildTaskCrmDefaultProperties,
  buildTaskProjectDefaultProperty,
} from '@entity/extractors-property';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { Property } from '@property/types';
import { crmAccessAllowed } from '@service-storage/crm-access-authority';

/** Companies and Contacts lead a task's list rows, so setting one doesn't move its row. */
export const TASK_CRM_PROPERTY_ORDER: readonly string[] = [
  SYSTEM_PROPERTY_IDS.COMPANIES,
  SYSTEM_PROPERTY_IDS.CONTACTS,
];

type TaskDefaultPropertiesOptions = {
  withStartDate: boolean;
  signedIn: boolean;
};

/**
 * The rows a task's Properties panel shows before they hold a value. Companies
 * and Contacts go to the people the task composer's Customer / Contact pill
 * shows to: signed in, and not denied CRM access.
 */
export function taskDefaultProperties(
  options: TaskDefaultPropertiesOptions
): Property[] {
  const project = buildTaskProjectDefaultProperty();
  const startDate = options.withStartDate
    ? [buildStartDateDefaultProperty()]
    : [];
  const crmRecords =
    options.signedIn && crmAccessAllowed()
      ? buildTaskCrmDefaultProperties()
      : [];
  return [project, ...startDate, ...crmRecords];
}
