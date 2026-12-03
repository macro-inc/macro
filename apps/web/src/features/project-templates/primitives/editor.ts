import type { Property } from '@property/types';
import type { ProjectComposerDraft } from '../../projects/primitives/create-project';
import type { TemplateContents } from '../../templates/core/contents';

/** Project fields share the template contents contract without transport metadata. */
export function projectTemplateContents(
  draft: ProjectComposerDraft,
  definitions: readonly Property[]
): TemplateContents {
  return {
    title: draft.name,
    descriptionMarkdown: draft.description,
    shareWithTeam: draft.shareWithTeam,
    propertyIds: definitions.map((property) => property.propertyDefinitionId),
    propertyDefaults: Object.fromEntries(
      draft.properties.map(({ property, value }) => [
        property.propertyDefinitionId,
        value,
      ])
    ),
    dates: draft.templateDateState?.dates,
  };
}

/** Seed the ordinary project form for an isolated template editing session. */
export function projectTemplateDraft(
  contents: TemplateContents,
  definitions: readonly Property[]
): ProjectComposerDraft {
  return {
    name: contents.title ?? '',
    description: contents.descriptionMarkdown,
    shareWithTeam: contents.shareWithTeam ?? true,
    properties: definitions.flatMap((property) => {
      const value = contents.propertyDefaults[property.propertyDefinitionId];
      return value ? [{ property, value }] : [];
    }),
    templateDateState: {
      dates: contents.dates,
      appliedAt: new Date().toISOString(),
    },
  };
}
