import {
  buildStartDateDefaultProperty,
  buildTaskCrmDefaultProperties,
  buildTaskProjectDefaultProperty,
} from '@entity/extractors-property';
import type { Property } from '@property/types';
import { crmAccessAllowed } from '@service-storage/crm-access-authority';

/**
 * The rows a task's Properties panel shows before they hold a value. Companies
 * and Contacts go to the members the task composer's Customer / Contact pill
 * shows to.
 */
export function taskDefaultProperties(withStartDate: boolean): Property[] {
  const project = buildTaskProjectDefaultProperty();
  const startDate = withStartDate ? [buildStartDateDefaultProperty()] : [];
  const crmRecords = crmAccessAllowed() ? buildTaskCrmDefaultProperties() : [];
  return [project, ...startDate, ...crmRecords];
}
