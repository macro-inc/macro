import type { Property, PropertyApiValues } from '@property/types';
import { createSignal } from 'solid-js';
import type {
  ProjectCreationInput,
  ProjectPropertyDraft,
  ProjectsContext,
  ProjectTagDraft,
} from '../context/projects-context';
import type { ProjectDetail } from '../core/project';

export type ProjectComposerDraft = ProjectCreationInput & {
  error?: string;
  /**
   * Values Clear Draft keeps, such as the company or contact a project is
   * created from, as the task composer keeps its preset.
   */
  preset?: ProjectPropertyDraft[];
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

export function createProjectComposer(
  commands: ReturnType<ProjectsContext['createCommands']>,
  initial?: ProjectComposerDraft
) {
  const [name, setName] = createSignal(initial?.name ?? '');
  const [description, setDescription] = createSignal(
    initial?.description ?? ''
  );
  const [shareWithTeam, setShareWithTeam] = createSignal(
    initial?.shareWithTeam ?? true
  );
  const preset = initial?.preset ?? [];
  const byDefinition = (properties: readonly ProjectPropertyDraft[]) =>
    new Map<string, ProjectPropertyDraft>(
      properties.map((draft) => [draft.property.propertyDefinitionId, draft])
    );
  const [drafts, setDrafts] = createSignal(
    byDefinition(initial?.properties ?? [])
  );
  const [tags, setTags] = createSignal<readonly ProjectTagDraft[]>(
    initial?.tags ?? []
  );
  // A submitted composer is finished; its host closes it.
  const [pending, setPending] = createSignal(false);
  const [error, setError] = createSignal(initial?.error);
  const snapshot = (): ProjectComposerDraft => ({
    name: name(),
    description: description(),
    shareWithTeam: shareWithTeam(),
    properties: [...drafts().values()],
    tags: tags(),
    error: error(),
    ...(preset.length ? { preset } : {}),
  });
  const changedProperties = () =>
    drafts().size !== preset.length ||
    preset.some(
      (draft) => drafts().get(draft.property.propertyDefinitionId) !== draft
    );
  return {
    name,
    setName,
    description,
    setDescription,
    shareWithTeam,
    setShareWithTeam,
    drafts,
    tags,
    /** The tag options drafted for one tag set. */
    tagOptionIds: (propertyDefinitionId: string) =>
      tags().find((tag) => tag.propertyDefinitionId === propertyDefinitionId)
        ?.optionIds ?? [],
    setTagOptionIds(propertyDefinitionId: string, optionIds: string[]) {
      setTags((previous) => [
        ...previous.filter(
          (tag) => tag.propertyDefinitionId !== propertyDefinitionId
        ),
        ...(optionIds.length ? [{ propertyDefinitionId, optionIds }] : []),
      ]);
    },
    pending,
    error,
    snapshot,
    /** Whether there is anything for Clear Draft to clear. */
    edited: () =>
      Boolean(name() || description().trim()) ||
      changedProperties() ||
      tags().length > 0,
    clear() {
      if (pending()) return;
      setName('');
      setDescription('');
      setShareWithTeam(true);
      setDrafts(byDefinition(preset));
      setTags([]);
      setError(undefined);
    },
    saveDraft: (property: Property, value: PropertyApiValues) =>
      setDrafts((previous) =>
        new Map(previous).set(property.propertyDefinitionId, {
          property,
          value,
        })
      ),
    /** Starts creation once, or returns nothing when there is nothing to submit. */
    submit(): ProjectComposerSubmission | undefined {
      if (pending() || !name().trim()) return;
      setPending(true);
      const { error: _stale, preset: _preset, ...draft } = snapshot();
      return {
        draft,
        result: commands.create({ ...draft, name: draft.name.trim() }),
      };
    },
  };
}
