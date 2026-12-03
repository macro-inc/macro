import type { PropertyDefinitionDomain } from '@property/types';
import type { TaskTemplate } from '@service-storage/generated/schemas/taskTemplate';
import type { TaskTemplateConfiguration } from '@service-storage/generated/schemas/taskTemplateConfiguration';
import type {
  SavedTaskTemplate,
  SelectableTaskTemplate,
} from '../../task-composer/core/template-selection';
import { templateContents as taskTemplateContents } from '../../templates/queries/configuration';

export {
  templateConfiguration as taskTemplateConfiguration,
  templateContents as taskTemplateContents,
} from '../../templates/queries/configuration';
export function taskTemplateForComposer(
  template: TaskTemplate,
  definitions: readonly PropertyDefinitionDomain[]
): SelectableTaskTemplate {
  const available = new Set(definitions.map((definition) => definition.id));
  return {
    id: template.id,
    name: template.name,
    teamId: template.teamId ?? null,
    revision: template.revision,
    contents: taskTemplateContents(template.configuration, definitions),
    canManage: template.canManage,
    hasUnavailableProperties: template.configuration.propertyIds.some(
      (id) => !available.has(id)
    ),
  };
}

/** The read before an update can confirm a response lost after the write. */
export function isConfirmedTemplateUpdate(
  observed: TaskTemplate,
  original: SavedTaskTemplate,
  viewerId: string,
  name: string,
  requested: TaskTemplateConfiguration
): boolean {
  if (
    observed.id !== original.id ||
    observed.revision !== original.revision + 1 ||
    !observed.canManage ||
    observed.name !== name ||
    (observed.teamId ?? null) !== original.teamId ||
    (original.teamId === null && observed.userId !== viewerId) ||
    (original.teamId !== null && observed.userId != null)
  )
    return false;

  const normalize = (configuration: TaskTemplateConfiguration) =>
    JSON.stringify({
      dates: configuration.dates ?? undefined,
      title: configuration.title ?? '',
      shareWithTeam: configuration.shareWithTeam ?? undefined,
      propertyIds: configuration.propertyIds,
      descriptionMarkdown: configuration.descriptionMarkdown,
      defaults: (configuration.defaults ?? [])
        .map((item) => {
          const value = item.value;
          if (value.type === 'date') {
            return {
              propertyId: item.propertyId,
              value: {
                type: value.type,
                value: new Date(value.value).toISOString(),
              },
            };
          }
          if (value.type === 'date_range') {
            return {
              propertyId: item.propertyId,
              value: {
                type: value.type,
                value: {
                  start: new Date(value.value.start).toISOString(),
                  end: new Date(value.value.end).toISOString(),
                },
              },
            };
          }
          return item;
        })
        .sort((a, b) => a.propertyId.localeCompare(b.propertyId)),
    });
  return normalize(observed.configuration) === normalize(requested);
}
