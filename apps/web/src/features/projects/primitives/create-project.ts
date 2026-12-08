import { buildStartDateDefaultProperty } from '@entity/extractors-property/property-helpers';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { Property, PropertyApiValues } from '@property/types';
import { dateFieldOf } from '@property/utils/start-due';
import { batch } from 'solid-js';
import { createStore, unwrap } from 'solid-js/store';
import {
  fillProjectTemplate,
  type SavedProjectTemplate,
} from '../../project-templates/core/template';
import {
  createTemplateDateDefaults,
  type TemplateDateSnapshot,
} from '../../templates/primitives/date-defaults';
import type {
  ProjectCreationInput,
  ProjectPropertyDraft,
  ProjectsContext,
  ProjectTagDraft,
} from '../context/projects-context';
import type { ProjectDetail } from '../core/project';

export type ProjectComposerDraft = ProjectCreationInput & {
  error?: string;
  /** Values Clear Draft keeps, such as the company or contact launch context. */
  preset?: ProjectPropertyDraft[];
  templateDateState?: TemplateDateSnapshot;
};

/** What the composer hands its host: it closes, and the host owns the outcome. */
export type ProjectComposerSubmission = {
  draft: ProjectComposerDraft;
  result: Promise<ProjectDetail>;
};

/** Reopens a failed submission with its draft and the server's reason. */
export function failedProjectDraft(
  draft: ProjectComposerDraft,
  error: unknown
): ProjectComposerDraft {
  return {
    ...draft,
    error:
      error instanceof Error && error.message
        ? error.message
        : 'Could not create project.',
  };
}

function withStartDate(properties: readonly Property[]): readonly Property[] {
  return properties.some(
    (property) =>
      property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.START_DATE
  )
    ? properties
    : [...properties, buildStartDateDefaultProperty()];
}

type ComposerState = ProjectCreationInput & {
  pending: boolean;
  error?: string;
};

export function createProjectComposer(
  commands: ReturnType<ProjectsContext['createCommands']>,
  initial?: ProjectComposerDraft,
  templatesEnabled: () => boolean = () => true
) {
  const preset = initial?.preset ?? [];
  let definitions: readonly Property[] =
    initial?.properties.map((draft) => draft.property) ?? [];
  const [state, setState] = createStore<ComposerState>({
    name: initial?.name ?? '',
    description: initial?.description ?? '',
    shareWithTeam: initial?.shareWithTeam ?? true,
    parentFolderId: initial?.parentFolderId ?? null,
    properties: initial?.properties ?? [],
    tags: initial?.tags ?? [],
    templateApplication: initial?.templateApplication,
    pending: false,
    error: initial?.error,
  });
  const recovering = () => Boolean(state.templateApplication?.request);
  const rawSave = (property: Property, value: PropertyApiValues) =>
    setState({
      properties: [
        ...state.properties.filter(
          (item) =>
            item.property.propertyDefinitionId !== property.propertyDefinitionId
        ),
        { property, value },
      ],
    });
  const valueDate = (id: string) => {
    const value = state.properties.find(
      (item) => item.property.propertyDefinitionId === id
    )?.value;
    return value?.valueType === 'DATE' && value.value
      ? new Date(value.value)
      : null;
  };
  const dateDefaults = createTemplateDateDefaults({
    initial: initial?.templateDateState,
    timeZone: () => Intl.DateTimeFormat().resolvedOptions().timeZone,
    read: () => ({
      start: valueDate(SYSTEM_PROPERTY_IDS.START_DATE),
      due: valueDate(SYSTEM_PROPERTY_IDS.DUE_DATE),
    }),
    write: (field, value) => {
      const id =
        field === 'start'
          ? SYSTEM_PROPERTY_IDS.START_DATE
          : SYSTEM_PROPERTY_IDS.DUE_DATE;
      const property = definitions.find(
        (item) => item.propertyDefinitionId === id
      );
      if (property) rawSave(property, { valueType: 'DATE', value });
    },
  });
  const snapshot = (): ProjectComposerDraft => ({
    name: state.name,
    description: state.description,
    shareWithTeam: state.shareWithTeam,
    ...(state.parentFolderId !== undefined && state.parentFolderId !== null
      ? { parentFolderId: state.parentFolderId }
      : {}),
    properties: structuredClone(unwrap(state.properties)),
    tags: structuredClone(unwrap(state.tags ?? [])),
    error: state.error,
    ...(state.templateApplication
      ? {
          templateApplication: structuredClone(
            unwrap(state.templateApplication)
          ),
        }
      : {}),
    ...(dateDefaults.dates()
      ? { templateDateState: dateDefaults.snapshot() }
      : {}),
    ...(preset.length ? { preset } : {}),
  });
  let baseline: string | undefined;
  const comparable = () => JSON.stringify({ ...snapshot(), error: undefined });
  const changedProperties = () =>
    state.properties.length !== preset.length ||
    preset.some((draft) => {
      const current = state.properties.find(
        (item) =>
          item.property.propertyDefinitionId ===
          draft.property.propertyDefinitionId
      );
      return JSON.stringify(current?.value) !== JSON.stringify(draft.value);
    });
  return {
    name: () => state.name,
    setName: (name: string) => {
      if (!recovering()) setState('name', name);
    },
    description: () => state.description,
    setDescription: (description: string) => {
      if (!recovering()) setState('description', description);
    },
    shareWithTeam: () => state.shareWithTeam,
    setShareWithTeam: (share: boolean) => {
      if (!recovering()) setState('shareWithTeam', share);
    },
    parentFolderId: () => state.parentFolderId ?? null,
    setParentFolderId: (parentFolderId: string | null) => {
      if (!recovering()) setState('parentFolderId', parentFolderId);
    },
    drafts: () =>
      new Map(
        state.properties.map((item) => [
          item.property.propertyDefinitionId,
          item,
        ])
      ),
    pending: () => state.pending,
    recovering,
    error: () => state.error,
    dateDefaults,
    tags: (): readonly ProjectTagDraft[] => state.tags ?? [],
    /** The tag options drafted for one tag set. */
    tagOptionIds: (propertyDefinitionId: string) =>
      state.tags?.find(
        (tag) => tag.propertyDefinitionId === propertyDefinitionId
      )?.optionIds ?? [],
    setTagOptionIds(propertyDefinitionId: string, optionIds: string[]) {
      if (recovering()) return;
      setState('tags', (previous = []) => [
        ...previous.filter(
          (tag) => tag.propertyDefinitionId !== propertyDefinitionId
        ),
        ...(optionIds.length ? [{ propertyDefinitionId, optionIds }] : []),
      ]);
    },
    snapshot,
    template: () => state.templateApplication?.template,
    templateDirty: () =>
      baseline
        ? comparable() !== baseline
        : Boolean(
            state.name ||
              state.description.trim() ||
              changedProperties() ||
              state.tags?.length
          ),
    setDefinitions: (value: readonly Property[]) => {
      definitions = withStartDate(value);
    },
    detachTemplate: () => {
      if (!recovering()) setState('templateApplication', undefined);
    },
    /** The caller confirms replacing edited fields before applying. */
    applyTemplate(
      template: SavedProjectTemplate,
      available: readonly Property[] = definitions
    ) {
      if (state.pending || recovering()) return;
      available = withStartDate(available);
      const availableIds = new Set(
        available.map((property) => property.propertyDefinitionId)
      );
      definitions = [
        ...available,
        ...preset
          .filter(
            (item) => !availableIds.has(item.property.propertyDefinitionId)
          )
          .map((item) => item.property),
      ];
      const contents = fillProjectTemplate(
        {
          title: '',
          descriptionMarkdown: '',
          shareWithTeam: state.shareWithTeam,
          propertyIds: preset.map(
            (draft) => draft.property.propertyDefinitionId
          ),
          propertyDefaults: Object.fromEntries(
            preset.map((draft) => [
              draft.property.propertyDefinitionId,
              draft.value,
            ])
          ),
        },
        template.contents,
        new Set(available.map((property) => property.propertyDefinitionId))
      );
      batch(() => {
        setState({
          name: contents.title ?? '',
          description: contents.descriptionMarkdown,
          shareWithTeam: contents.shareWithTeam ?? state.shareWithTeam,
          properties: definitions.flatMap((property) => {
            const value =
              contents.propertyDefaults[property.propertyDefinitionId];
            return value ? [{ property, value }] : [];
          }),
          tags: [],
          templateApplication: {
            template: structuredClone(template),
            creationId: crypto.randomUUID(),
          },
          error: undefined,
        });
        dateDefaults.apply(contents.dates);
      });
      baseline = comparable();
    },
    /** Whether there is anything for Clear Draft to clear. */
    edited: () =>
      Boolean(state.name || state.description.trim()) ||
      changedProperties() ||
      Boolean(state.tags?.length),
    clear() {
      if (state.pending) return;
      setState({
        name: '',
        description: '',
        shareWithTeam: true,
        parentFolderId: initial?.parentFolderId ?? null,
        properties: preset,
        tags: [],
        templateApplication: undefined,
        error: undefined,
      });
      dateDefaults.restore(undefined);
      baseline = undefined;
    },
    saveDraft(property: Property, value: PropertyApiValues) {
      if (recovering()) return;
      const field = dateFieldOf(property.propertyDefinitionId);
      if (field && value.valueType === 'DATE' && dateDefaults.dates())
        dateDefaults.setAbsolute(
          field,
          value.value ? new Date(value.value) : null
        );
      rawSave(property, value);
    },
    /** Starts creation once, or returns nothing when there is nothing to submit. */
    submit(): ProjectComposerSubmission | undefined {
      if (state.pending || !state.name.trim()) return;
      setState('pending', true);
      const { error: _stale, preset, templateDateState, ...draft } = snapshot();
      if (!templatesEnabled() && !draft.templateApplication?.request)
        delete draft.templateApplication;
      return {
        draft: {
          ...draft,
          ...(preset ? { preset } : {}),
          ...(templateDateState ? { templateDateState } : {}),
        },
        result: commands.create({ ...draft, name: draft.name.trim() }),
      };
    },
  };
}

export type ProjectComposer = ReturnType<typeof createProjectComposer>;
