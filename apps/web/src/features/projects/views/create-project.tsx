import { t } from '@app/lib/i18n';
import type { EditorControls } from '@core/component/LexicalMarkdown/builder/types';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { buildStartDateDefaultProperty } from '@entity/extractors-property';
import ArrowsOutIcon from '@icon/system/regular/arrows-out.svg';
import XIcon from '@icon/system/regular/x.svg';
import { PropertyValuePill } from '@property/component/PropertyValuePill';
import { startDueEditorFor } from '@property/editors/popover/start-due-editor-for';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import {
  InlineTagsPill,
  InlineTagsSheetPill,
} from '@property/tags/EntityRowTags';
import { useTagSetsReady } from '@property/tags/tag-sets-context';
import { useLocalDocTags } from '@property/tags/useDocTags';
import type { Property } from '@property/types';
import { isDateProperty } from '@property/utils';
import { type DateField, dateFieldOf } from '@property/utils/start-due';
import { Button, EntityComposer, ToggleSwitch } from '@ui';
import { $getRoot } from 'lexical';
import { createMemo, For, onMount, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { ProjectDescriptionComposer } from '../components/project-description-composer';
import { useProjectsContext } from '../context/projects-context';
import { PROJECT_NAME_ATTRIBUTE } from '../new-project-name-focus';
import {
  createProjectComposer,
  type ProjectComposerDraft,
  type ProjectComposerSubmission,
} from '../primitives/create-project';
import { withProjectPropertyValue } from '../primitives/property-draft';

export function CreateProject(props: {
  initialDraft?: ProjectComposerDraft;
  onClose(): void;
  /** The server creates the project after the host has closed the composer. */
  onSubmit(submission: ProjectComposerSubmission): void;
  onContinueInSplit?(draft: ProjectComposerDraft): void;
}) {
  const context = useProjectsContext();
  const definitions = context.createPropertyDefinitionsSource();
  const composer = createProjectComposer(
    context.createCommands(),
    props.initialDraft
  );
  const tags = useLocalDocTags(
    (definitionId) => [...composer.tagOptionIds(definitionId)],
    (definition, optionIds) =>
      composer.setTagOptionIds(definition.id, optionIds)
  );
  // With start dates, a Start Date pill sits right before the Due Date pill,
  // as in the project's header, and each opens its own date's picker.
  const startDateEnabled = () => context.startDatesEnabled?.() ?? false;
  const drafted = (property: Property) =>
    withProjectPropertyValue(
      property,
      composer.drafts().get(property.propertyDefinitionId)?.value
    );
  const draftedStart = () => {
    const property = drafted(buildStartDateDefaultProperty());
    return isDateProperty(property) ? property : undefined;
  };
  const draftedDue = () => {
    const due = definitions
      .properties()
      .find(
        (property) =>
          property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.DUE_DATE
      );
    const property = due && drafted(due);
    return property && isDateProperty(property) ? property : undefined;
  };
  const offeredPills = createMemo(() => {
    const shown = definitions.properties();
    if (!startDateEnabled()) return shown;
    const due = shown.findIndex(
      (property) =>
        property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.DUE_DATE
    );
    if (due < 0) return shown;
    return [
      ...shown.slice(0, due),
      buildStartDateDefaultProperty(),
      ...shown.slice(due),
    ];
  });
  // A draft can start with values the composer has no pill for, such as the
  // customer a project is created from; they follow the other pills.
  const draftOnlyPills = createMemo(() => {
    const offered = offeredPills().map(
      (property) => property.propertyDefinitionId
    );
    return [...composer.drafts().values()]
      .map((draft) => draft.property)
      .filter(
        (property) =>
          !offered.includes(property.propertyDefinitionId) &&
          property.propertyDefinitionId !== SYSTEM_PROPERTY_IDS.START_DATE
      );
  });
  const pills = () => [...offeredPills(), ...draftOnlyPills()];
  const datesEditor = (field: DateField) =>
    startDueEditorFor({
      field,
      enabled: startDateEnabled,
      other: field === 'start' ? draftedDue : draftedStart,
      saveOther: async (property, value) => composer.saveDraft(property, value),
    });
  const editors = { start: datesEditor('start'), due: datesEditor('due') };
  const editorFor = (property: Property) => {
    const field = dateFieldOf(property.propertyDefinitionId);
    return field ? editors[field] : undefined;
  };
  const datePrefix = (property: Property) => {
    if (!startDateEnabled()) return undefined;
    const field = dateFieldOf(property.propertyDefinitionId);
    if (!field) return undefined;
    return field === 'start' ? t('taskDates.start') : t('taskDates.due');
  };
  let titleInput: HTMLInputElement | undefined;
  let description: EditorControls | undefined;
  onMount(() => titleInput?.focus());
  const focusDescriptionStart = () => {
    const editor = description?.getLexical();
    if (!editor) return;
    editor.update(() => $getRoot().getFirstChild()?.selectStart());
    editor.focus();
  };
  const tagSetsReady = useTagSetsReady();
  // A tag deleted while the draft was open would fail the whole create.
  const dropDeletedTags = () => {
    if (!tagSetsReady()) return;
    const known = new Set(tags.appliedTags().map((tag) => tag.optionId));
    for (const draft of composer.tags())
      composer.setTagOptionIds(
        draft.propertyDefinitionId,
        draft.optionIds.filter((id) => known.has(id))
      );
  };
  const submit = () => {
    dropDeletedTags();
    const submission = composer.submit();
    if (submission) props.onSubmit(submission);
  };

  return (
    <form
      class="h-full min-h-0"
      aria-label="New project"
      onSubmit={(event) => {
        event.preventDefault();
        submit();
      }}
      onKeyDown={(event) => {
        if (
          event.key === 'Enter' &&
          (event.metaKey || event.ctrlKey) &&
          !event.isComposing
        ) {
          event.preventDefault();
          event.stopPropagation();
          submit();
        }
      }}
    >
      <EntityComposer.Root>
        <EntityComposer.Header>
          <div class="flex-1 flex items-center">
            <Show when={props.onContinueInSplit}>
              <Button
                variant="ghost"
                tabIndex={-1}
                aria-label="Continue editing in split"
                tooltip="Continue editing in split"
                size="icon-md"
                disabled={composer.pending()}
                onClick={() => props.onContinueInSplit?.(composer.snapshot())}
              >
                <ArrowsOutIcon class="size-4 shrink-0 pointer-events-none" />
              </Button>
            </Show>
          </div>
          <Show when={composer.edited()}>
            <Button
              tabIndex={-1}
              tooltip="Clear Draft"
              size="xs"
              variant="secondary"
              disabled={composer.pending()}
              onClick={() => {
                composer.clear();
                description?.clear();
                titleInput?.focus();
              }}
            >
              Clear Draft
            </Button>
          </Show>
          <Button
            variant="ghost"
            tabIndex={-1}
            aria-label="Close"
            tooltip="Close"
            size="icon-md"
            disabled={composer.pending()}
            onClick={props.onClose}
          >
            <XIcon class="size-4 shrink-0 pointer-events-none" />
          </Button>
        </EntityComposer.Header>
        <EntityComposer.Main class="min-h-28 justify-between">
          <EntityComposer.Title>
            <input
              ref={titleInput}
              autofocus
              aria-label="Project name"
              {...{ [PROJECT_NAME_ATTRIBUTE]: '' }}
              placeholder="Project name"
              class="ph-no-capture w-full min-w-0 text-xl/7 font-medium outline-none bg-transparent placeholder:text-ink-placeholder"
              value={composer.name()}
              required
              disabled={composer.pending()}
              onInput={(event) => composer.setName(event.currentTarget.value)}
              onKeyDown={(event) => {
                if (
                  event.isComposing ||
                  event.metaKey ||
                  event.ctrlKey ||
                  event.shiftKey ||
                  event.altKey ||
                  (event.key !== 'Enter' && event.key !== 'ArrowDown')
                ) {
                  return;
                }
                event.preventDefault();
                focusDescriptionStart();
              }}
            />
          </EntityComposer.Title>
          <EntityComposer.Body>
            <ProjectDescriptionComposer
              initialValue={composer.description()}
              disabled={composer.pending()}
              onChange={composer.setDescription}
              onSubmit={submit}
              onLeaveStart={() => titleInput?.focus()}
              ref={(controls) => {
                description = controls;
              }}
            />
          </EntityComposer.Body>
          <div>
            <EntityComposer.Properties>
              <Show when={!composer.pending()}>
                {/* The same pill picks tags in a stacked sheet on touch. */}
                <Dynamic
                  component={
                    isTouchDevice() ? InlineTagsSheetPill : InlineTagsPill
                  }
                  docTags={tags}
                  variant="secondary"
                  size="xs"
                  showPlaceholder
                  class="shrink-0"
                />
              </Show>
              <For each={pills()}>
                {(property) => (
                  <PropertyValuePill
                    variant="secondary"
                    size="xs"
                    property={drafted(property)}
                    prefix={datePrefix(property)}
                    editor={editorFor(property)}
                    canEdit={!composer.pending()}
                    entitySelfFilter={{ entityType: 'INITIATIVE' }}
                    onSave={async (_, value) => {
                      composer.saveDraft(property, value);
                    }}
                  />
                )}
              </For>
            </EntityComposer.Properties>
            <Show when={definitions.loading()}>
              <p role="status" class="text-xs text-ink-muted">
                Loading properties…
              </p>
            </Show>
            <Show when={definitions.error()}>
              <p role="status" class="text-xs text-ink-muted">
                Properties are unavailable. You can set them after creating the
                project.
              </p>
            </Show>
          </div>
        </EntityComposer.Main>
        <Show when={composer.error()}>
          {(error) => (
            <p
              role="alert"
              class="border-t border-edge-muted px-2 pt-3 text-sm text-failure"
            >
              {error()}
            </p>
          )}
        </Show>
        <EntityComposer.Footer class="items-center flex-wrap">
          <ToggleSwitch
            class="shrink-0 ml-0.5"
            checked={composer.shareWithTeam()}
            disabled={composer.pending()}
            onChange={composer.setShareWithTeam}
            label="Share with my team"
            labelClass="text-xs text-ink-muted font-normal whitespace-nowrap"
          />
          <EntityComposer.Submit
            type="submit"
            variant="primary"
            size="sm"
            class="ml-auto"
            hasContent={Boolean(composer.name().trim())}
            disabled={composer.pending() || !composer.name().trim()}
          >
            Create Project
          </EntityComposer.Submit>
        </EntityComposer.Footer>
      </EntityComposer.Root>
    </form>
  );
}
