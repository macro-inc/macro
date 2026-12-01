import { useCrmRecordRows } from '@app/features/crm/crm-record-properties';
import {
  buildStartDateDefaultProperty,
  buildTaskProjectDefaultProperty,
} from '@entity/extractors-property';
import type { Property } from '@property/types';
import type { Accessor } from 'solid-js';

export type TaskPanelRows = {
  /**
   * The rows a task's Properties panel shows before they hold a value: Project,
   * Start Date when start dates are on, and Companies and Contacts for people
   * who can use CRM, the audience of the composer's Customer / Contact pill.
   */
  defaults: Accessor<Property[]>;
  /** Companies and Contacts, set or not, for people who can't use CRM. */
  hiddenDefinitionIds: Accessor<readonly string[]>;
  /** Add property offers neither the rows above nor the ones left out. */
  addPropertyHiddenDefinitionIds: Accessor<string[]>;
};

export function useTaskPanelRows(
  withStartDate: Accessor<boolean>
): TaskPanelRows {
  const crmRecordRows = useCrmRecordRows();
  const defaults = () => [
    buildTaskProjectDefaultProperty(),
    ...(withStartDate() ? [buildStartDateDefaultProperty()] : []),
    ...crmRecordRows.defaults(),
  ];
  return {
    defaults,
    hiddenDefinitionIds: crmRecordRows.hiddenDefinitionIds,
    addPropertyHiddenDefinitionIds: () => [
      ...defaults().map((property) => property.propertyDefinitionId),
      ...crmRecordRows.hiddenDefinitionIds(),
    ],
  };
}
