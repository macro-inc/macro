import { useCrmRecordRows } from '@app/features/crm/crm-record-properties';
import {
  buildAgentDefaultProperty,
  buildStartDateDefaultProperty,
  buildTaskProjectDefaultProperty,
} from '@entity/extractors-property';
import type { EntityPropertiesSectionProps } from '@property/side-panel/properties/EntityPropertiesSection';
import type { Accessor } from 'solid-js';

/** The rows a markdown item's Properties panel adds, leaves out and doesn't offer. */
export type MarkdownPanelRows = Required<
  Pick<
    EntityPropertiesSectionProps,
    | 'defaultProperties'
    | 'hidePropertyDefinitionIds'
    | 'addPropertyHiddenDefinitionIds'
  >
>;

/**
 * Spread onto the panel's `EntityPropertiesSection`:
 * - `defaultProperties`: the rows a task shows before they hold a value:
 *   Project, Agent, Start Date when start dates are on, and Companies and Contacts for
 *   people who can use CRM, the audience of the composer's Customer / Contact
 *   pill. A plain document gets none.
 * - `hidePropertyDefinitionIds`: Companies and Contacts, set or not, for people
 *   who can't use CRM, on a task or a plain document alike.
 * - `addPropertyHiddenDefinitionIds`: Add property offers neither.
 */
export function useMarkdownPanelRows(
  isTask: Accessor<boolean>,
  withStartDate: Accessor<boolean>
): MarkdownPanelRows {
  const crmRecordRows = useCrmRecordRows();
  const defaults = () =>
    isTask()
      ? [
          buildTaskProjectDefaultProperty(),
          buildAgentDefaultProperty(),
          ...(withStartDate() ? [buildStartDateDefaultProperty()] : []),
          ...crmRecordRows.defaults(),
        ]
      : [];
  return {
    defaultProperties: defaults,
    get hidePropertyDefinitionIds() {
      return crmRecordRows.hiddenDefinitionIds();
    },
    addPropertyHiddenDefinitionIds: () => [
      ...defaults().map((property) => property.propertyDefinitionId),
      ...crmRecordRows.hiddenDefinitionIds(),
    ],
  };
}
