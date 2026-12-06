import { propertyValueToApi } from '@property/api/converters';
import type { ApplyRequest } from '@service-storage/generated/schemas/applyRequest';
import type { ProjectCreationInput } from '../../projects/context/projects-context';

/** Explicit blank values suppress defaults rather than being omitted during application. */
export function projectTemplateApplyInput(
  input: ProjectCreationInput,
  timeZone: string
): ApplyRequest {
  const application = input.templateApplication;
  if (!application) throw new Error('No project template selected');
  if (application.request) return structuredClone(application.request);
  const clearedPropertyIds: string[] = [];
  const propertyValues = input.properties.flatMap(({ property, value }) => {
    const converted = propertyValueToApi(value, property.isMultiSelect);
    if (!converted) {
      clearedPropertyIds.push(property.propertyDefinitionId);
      return [];
    }
    return [
      { propertyDefinitionId: property.propertyDefinitionId, value: converted },
    ];
  });
  // Tags are the viewer's own tag sets, not template fields, so they travel
  // with the project's values as in an ordinary create.
  for (const { propertyDefinitionId, optionIds } of input.tags ?? [])
    if (optionIds.length)
      propertyValues.push({
        propertyDefinitionId,
        value: { type: 'multi_select_option', option_ids: [...optionIds] },
      });
  return {
    creationId: application.creationId,
    templateId: application.template.id,
    revision: application.template.revision,
    timeZone,
    clearedPropertyIds,
    project: {
      name: input.name,
      description: input.description,
      shareWithTeam: input.shareWithTeam,
      propertyValues,
    },
  };
}
