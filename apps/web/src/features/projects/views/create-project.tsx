import { t } from '@app/lib/i18n';
import type { EditorControls } from '@core/component/LexicalMarkdown/builder/types';
import { setEditorStateFromMarkdown } from '@core/component/LexicalMarkdown/utils';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  buildAgentDefaultProperty,
  buildAssigneesDefaultProperty,
  buildStartDateDefaultProperty,
} from '@entity/extractors-property';
import { agentIdOf } from '@property/agent-field/agent-field';
import { AgentFieldProvider } from '@property/agent-field/agent-field-context';
import { confirmProjectAgent } from '@property/agent-field/confirm-project-agent';
import { PropertyValuePill } from '@property/component/PropertyValuePill';
import { startDueEditorFor } from '@property/editors/popover/start-due-editor-for';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { useAgentAssignees } from '@property/queries/agent-assignees';
import type { Property, PropertyApiValues } from '@property/types';
import { isDateProperty } from '@property/utils';
import {
  type DateField,
  dateFieldOf,
  withStartDateBeforeDue,
} from '@property/utils/start-due';
import { Button, EntityComposer, ToggleSwitch } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { $getRoot } from 'lexical';
import { createMemo, For, getOwner, onMount, Show } from 'solid-js';
import type { ProjectTemplateEditorSession } from '../../project-templates/context/project-templates';
import { projectTemplateContents } from '../../project-templates/primitives/editor';
import { ProjectTemplateControls } from '../../project-templates/views/project-template-controls';
import { TemplateDatePair } from '../../templates/components/template-date-pair';
import { TemplateDatePill } from '../../templates/components/template-date-pill';
import { TemplateNameStrip } from '../../templates/components/template-name-strip';
import { TemplateOwnershipToggle } from '../../templates/components/template-ownership-toggle';
import { TemplateDeleteAction } from '../../templates/template-delete-action';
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
  templateEditor?: ProjectTemplateEditorSession;
  onClose(): void;
  /** The server creates the project after the host has closed the composer. */
  onSubmit(submission: ProjectComposerSubmission): void;
  onContinueInSplit?(draft: ProjectComposerDraft): void;
}) {
  const context = useProjectsContext();
  const definitions = context.createPropertyDefinitionsSource();
  const composer = createProjectComposer(
    context.createCommands(),
    props.initialDraft,
    () => context.templates?.enabled() ?? false
  );
  const pending = () =>
    composer.pending() || Boolean(props.templateEditor?.saving());
  const fieldsDisabled = () => pending() || composer.recovering();
  if (props.templateEditor) {
    composer.setDefinitions(props.templateEditor.definitions);
    const snapshot = composer.dateDefaults.snapshot();
    composer.dateDefaults.apply(snapshot.dates, snapshot.appliedAt);
    composer.dateDefaults.beginNew();
  }
  // With start dates, a Start Date pill sits right before the Due Date pill,
  // as in the project's header, and each opens its own date's picker.
  const startDateEnabled = () =>
    Boolean(props.templateEditor || composer.dateDefaults.dates()) ||
    (context.startDatesEnabled?.() ?? false);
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
  const definitionOf = (definitionId: string) =>
    definitions
      .properties()
      .find((property) => property.propertyDefinitionId === definitionId);
  const draftedAgent = () =>
    drafted(
      definitionOf(SYSTEM_PROPERTY_IDS.AGENT) ?? buildAgentDefaultProperty()
    );
  // The Assignees and Agent pills are one People-and-Agents menu. A project
  // being composed has no tasks, so giving it an agent asks nothing here.
  const agentField = {
    entityType: 'INITIATIVE',
    assignees: () =>
      drafted(
        definitionOf(SYSTEM_PROPERTY_IDS.ASSIGNEES) ??
          buildAssigneesDefaultProperty()
      ),
    agent: draftedAgent,
    save: async (property: Property, value: PropertyApiValues) =>
      composer.saveDraft(property, value),
    project: () => ({ name: composer.name(), taskCount: async () => 0 }),
  };
  const offeredPills = createMemo(() => {
    const shown = definitions
      .properties()
      // The project's agent ends the row.
      .filter(
        (property) =>
          property.propertyDefinitionId !== SYSTEM_PROPERTY_IDS.AGENT
      );
    if (!startDateEnabled()) return shown;
    return withStartDateBeforeDue(shown, buildStartDateDefaultProperty());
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
          property.propertyDefinitionId !== SYSTEM_PROPERTY_IDS.START_DATE &&
          property.propertyDefinitionId !== SYSTEM_PROPERTY_IDS.AGENT
      );
  });
  const pills = () => {
    const values = [...offeredPills(), ...draftOnlyPills(), draftedAgent()];
    return props.templateEditor && draftedStart()
      ? values.filter(
          (property) =>
            property.propertyDefinitionId !== SYSTEM_PROPERTY_IDS.DUE_DATE
        )
      : values;
  };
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
    if (field && composer.dateDefaults.dates()) return undefined;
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
  onMount(() => {
    if (!props.templateEditor) titleInput?.focus();
  });
  const focusDescriptionStart = () => {
    const editor = description?.getLexical();
    if (!editor) return;
    editor.update(() => $getRoot().getFirstChild()?.selectStart());
    editor.focus();
  };
  const readTemplateContents = () =>
    projectTemplateContents(
      composer.snapshot(),
      props.templateEditor?.definitions ?? []
    );
  onMount(() => props.templateEditor?.onReady?.(readTemplateContents));
  const SharingToggle = () => (
    <ToggleSwitch
      class="min-w-0 max-w-full"
      checked={composer.shareWithTeam()}
      disabled={fieldsDisabled()}
      onChange={composer.setShareWithTeam}
      label="Share with my team"
      labelClass="min-w-0 truncate text-xs text-ink-muted font-normal"
    />
  );
  const submit = () => {
    if (props.templateEditor) {
      if (pending() || !props.templateEditor.name().trim()) return;
      fireAndForget(
        props.templateEditor.save(
          projectTemplateContents(
            composer.snapshot(),
            props.templateEditor.definitions
          )
        ),
        'project-templates'
      );
      return;
    }
    fireAndForget(createProject(), 'projects');
  };
  const dialogOwner = getOwner();
  // Names the template's agent; read only while a template is applied.
  const agents = useAgentAssignees(() => Boolean(composer.template()));
  const agentName = (agentId: string) =>
    agents().find((agent) => agent.id === agentId)?.name ??
    t('agentField.agent');
  // A template that gives the project an agent asks first: the agent then
  // works on every task created in the project, its starter tasks included.
  const createProject = async () => {
    const agentId = agentIdOf(draftedAgent());
    const templateAgent =
      composer.template()?.contents.propertyDefaults[SYSTEM_PROPERTY_IDS.AGENT];
    if (
      agentId &&
      templateAgent?.valueType === 'ENTITY' &&
      templateAgent.refs?.length
    ) {
      const confirmed = await confirmProjectAgent(
        {
          agentName: agentName(agentId),
          projectName: composer.name().trim(),
          taskCount: 0,
        },
        dialogOwner
      );
      if (!confirmed) return;
    }
    const submission = composer.submit();
    if (submission) props.onSubmit(submission);
  };

  return (
    <form
      class="h-full min-h-0"
      aria-label={
        props.templateEditor
          ? props.templateEditor.mode === 'new'
            ? t('create.projectTemplateNew')
            : t('create.projectTemplateEdit')
          : 'New project'
      }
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
          <div class="min-w-0 flex-1 flex items-center gap-2">
            <Show
              when={
                !props.templateEditor &&
                context.templates?.enabled() &&
                context.templates
              }
            >
              {(templates) => (
                <ProjectTemplateControls
                  composer={composer}
                  definitions={definitions}
                  capabilities={templates()}
                  onApplied={() => {
                    const editor = description?.getLexical();
                    if (editor)
                      setEditorStateFromMarkdown(
                        editor,
                        composer.description()
                      );
                  }}
                />
              )}
            </Show>
            <Show when={props.templateEditor}>
              {(editor) => (
                <TemplateNameStrip
                  mode={() => editor().mode}
                  name={editor().name}
                  saving={editor().saving}
                  onNameChange={editor().setName}
                  labels={{
                    name: t('create.projectTemplateName'),
                    placeholder: t('create.projectTemplateName'),
                  }}
                />
              )}
            </Show>
          </div>
          <Show when={props.templateEditor?.remove}>
            {(remove) => (
              <TemplateDeleteAction disabled={pending()} onDelete={remove()} />
            )}
          </Show>
          <Show when={!props.templateEditor && composer.edited()}>
            <Button
              tabIndex={-1}
              tooltip="Clear Draft"
              size="xs"
              variant="secondary"
              disabled={pending()}
              onClick={() => {
                composer.clear();
                description?.clear();
                titleInput?.focus();
              }}
            >
              Clear Draft
            </Button>
          </Show>
          <Show when={props.onContinueInSplit}>
            <EntityComposer.Expand
              disabled={fieldsDisabled()}
              onClick={() => props.onContinueInSplit?.(composer.snapshot())}
            />
          </Show>
          <EntityComposer.Close disabled={pending()} onClick={props.onClose} />
        </EntityComposer.Header>
        <EntityComposer.Main class="min-h-28 justify-between">
          <EntityComposer.Title>
            <input
              ref={titleInput}
              autofocus={!props.templateEditor}
              aria-label="Project name"
              {...{ [PROJECT_NAME_ATTRIBUTE]: '' }}
              placeholder="Project name"
              class="ph-no-capture w-full min-w-0 text-xl/7 font-medium outline-none bg-transparent placeholder:text-ink-placeholder"
              value={composer.name()}
              required={!props.templateEditor}
              disabled={fieldsDisabled()}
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
              disabled={fieldsDisabled()}
              onChange={composer.setDescription}
              onSubmit={submit}
              onLeaveStart={() => titleInput?.focus()}
              ref={(controls) => {
                description = controls;
              }}
            />
          </EntityComposer.Body>
          <div>
            <AgentFieldProvider field={agentField}>
              <EntityComposer.Properties>
                <For each={pills()}>
                  {(property) => {
                    const templateDate = () => {
                      const value = drafted(property);
                      const field = dateFieldOf(value.propertyDefinitionId);
                      return props.templateEditor &&
                        isDateProperty(value) &&
                        field
                        ? { value, field }
                        : undefined;
                    };
                    return (
                      <Show
                        when={templateDate()}
                        fallback={
                          <PropertyValuePill
                            variant="secondary"
                            size="xs"
                            property={drafted(property)}
                            prefix={datePrefix(property)}
                            editor={editorFor(property)}
                            canEdit={!fieldsDisabled()}
                            entitySelfFilter={{ entityType: 'INITIATIVE' }}
                            onSave={async (_, value) => {
                              composer.saveDraft(property, value);
                            }}
                          />
                        }
                      >
                        {(date) => (
                          <Show
                            when={date().field === 'start'}
                            fallback={
                              <TemplateDatePill
                                property={date().value}
                                field={date().field}
                                defaults={composer.dateDefaults}
                                disabled={fieldsDisabled()}
                              />
                            }
                          >
                            <TemplateDatePair
                              start={date().value}
                              due={draftedDue()}
                              defaults={composer.dateDefaults}
                              disabled={fieldsDisabled()}
                            />
                          </Show>
                        )}
                      </Show>
                    );
                  }}
                </For>
              </EntityComposer.Properties>
            </AgentFieldProvider>
            <Show when={definitions.loading()}>
              <Skeleton.Root
                label="Loading properties"
                class="flex flex-wrap gap-2"
              >
                <Skeleton.Box radius="full" class="h-6 w-24" />
                <Skeleton.Box radius="full" class="h-6 w-24" />
                <Skeleton.Box radius="full" class="h-6 w-20" />
                <Skeleton.Box radius="full" class="h-6 w-28" />
              </Skeleton.Root>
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
        <Show when={composer.recovering()}>
          <p class="px-2 pt-2 text-xs text-ink-muted">
            Retry to finish the same project. Clear Draft starts a different
            project.
          </p>
        </Show>
        <EntityComposer.Footer class="items-center flex-wrap">
          <Show when={props.templateEditor} fallback={<SharingToggle />}>
            {(editor) => (
              <TemplateOwnershipToggle
                mode={editor().mode}
                team={editor().team}
                teamId={editor().teamId}
                saving={pending}
                onChange={editor().setTeamId}
              />
            )}
          </Show>
          <div class="ml-auto flex shrink-0 items-center gap-2">
            <Show when={props.templateEditor}>
              <Button
                variant="ghost"
                size="sm"
                disabled={pending()}
                onClick={props.onClose}
              >
                {t('create.taskTemplateCancel')}
              </Button>
            </Show>
            <EntityComposer.Submit
              type="submit"
              variant="primary"
              size="sm"
              class="ml-auto"
              hasContent={Boolean(
                props.templateEditor
                  ? props.templateEditor.name().trim()
                  : composer.name().trim()
              )}
              disabled={
                pending() ||
                !(props.templateEditor
                  ? props.templateEditor.name().trim()
                  : composer.name().trim())
              }
            >
              {props.templateEditor
                ? t('create.projectTemplateSave')
                : composer.recovering()
                  ? 'Retry creation'
                  : 'Create Project'}
            </EntityComposer.Submit>
          </div>
        </EntityComposer.Footer>
      </EntityComposer.Root>
    </form>
  );
}
