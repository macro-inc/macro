import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { buildAgentDefaultProperty } from '@entity/extractors-property';
import { PropertyValuePill } from '@property/component/PropertyValuePill';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { Property, PropertyApiValues } from '@property/types';
import { isDateProperty } from '@property/utils';
import { dateFieldOf } from '@property/utils/start-due';
import { Key } from '@solid-primitives/keyed';
import { Button, Dropdown, Input, TextField } from '@ui';
import { type Accessor, createSignal, For, Show } from 'solid-js';
import { unwrap } from 'solid-js/store';
import { withProjectPropertyValue } from '../../projects/primitives/property-draft';
import { TemplateDatePill } from '../../templates/components/template-date-pill';
import { resolveTemplateDates } from '../../templates/core/dates';
import { createTemplateDateDefaults } from '../../templates/primitives/date-defaults';
import { TemplateSelector } from '../../templates/template-selector';
import type { ProjectTemplateEditorSession } from '../context/project-templates';
import {
  MAX_STARTER_TASKS,
  moveStarterTask,
  type StarterTaskDraft,
} from '../core/template';

/** Ordered task blueprints stay inside the isolated template editor. */
export function StarterTasksEditor(props: {
  session: ProjectTemplateEditorSession;
  projectStart: Accessor<Date>;
}) {
  const update = (task: StarterTaskDraft) =>
    props.session.setTasks(
      props.session
        .tasks()
        .map((current) => (current.key === task.key ? task : current))
    );
  return (
    <section class="flex flex-col gap-3">
      <h3 class="text-sm font-medium">
        {t('create.projectTemplateStarterTasks')}
      </h3>
      <Key each={props.session.tasks()} by="key">
        {(task, index) => (
          <div class="flex flex-col gap-2 border-b border-edge-muted pb-3">
            <div class="flex items-center gap-2">
              <span class="text-xs text-ink-muted">{index() + 1}</span>
              <Input
                value={task().contents.title ?? ''}
                placeholder={t('create.projectTemplateTaskTitle')}
                aria-label={t('create.projectTemplateTaskTitle')}
                disabled={props.session.saving()}
                onInput={(event) =>
                  update({
                    ...task(),
                    contents: {
                      ...task().contents,
                      title: event.currentTarget.value,
                    },
                  })
                }
              />
              <Button
                variant="ghost"
                size="xs"
                disabled={index() === 0 || props.session.saving()}
                onClick={() =>
                  props.session.setTasks(
                    moveStarterTask(props.session.tasks(), task().key, -1)
                  )
                }
              >
                {t('create.projectTemplateMoveUp')}
              </Button>
              <Button
                variant="ghost"
                size="xs"
                disabled={
                  index() === props.session.tasks().length - 1 ||
                  props.session.saving()
                }
                onClick={() =>
                  props.session.setTasks(
                    moveStarterTask(props.session.tasks(), task().key, 1)
                  )
                }
              >
                {t('create.projectTemplateMoveDown')}
              </Button>
              <Button
                variant="danger-ghost"
                size="xs"
                disabled={props.session.saving()}
                onClick={() =>
                  props.session.setTasks(
                    props.session
                      .tasks()
                      .filter((current) => current.key !== task().key)
                  )
                }
              >
                {t('create.projectTemplateRemoveTask')}
              </Button>
            </div>
            <StarterTaskFields
              task={task}
              session={props.session}
              projectStart={props.projectStart}
              onChange={update}
            />
          </div>
        )}
      </Key>
      <Button
        variant="secondary"
        size="sm"
        disabled={
          props.session.saving() ||
          props.session.tasks().length >= MAX_STARTER_TASKS
        }
        onClick={() =>
          props.session.setTasks([
            ...props.session.tasks(),
            {
              key: crypto.randomUUID(),
              contents: {
                title: '',
                descriptionMarkdown: '',
                propertyIds: [],
                propertyDefaults: {},
                dates: { start: { type: 'relative', days: 0 }, due: null },
              },
              assignee: { kind: 'unassigned' },
            },
          ])
        }
      >
        {t('create.projectTemplateAddTask')}
      </Button>
    </section>
  );
}

function StarterTaskFields(props: {
  task: Accessor<StarterTaskDraft>;
  session: ProjectTemplateEditorSession;
  projectStart: Accessor<Date>;
  onChange(task: StarterTaskDraft): void;
}) {
  const [pickerOpen, setPickerOpen] = createSignal(false);
  const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  const dates = () =>
    resolveTemplateDates(
      props.task().contents.dates ?? { start: null, due: null },
      props.projectStart(),
      zone,
      undefined,
      true
    );
  const changeContents = (value: Partial<StarterTaskDraft['contents']>) =>
    props.onChange({
      ...props.task(),
      contents: { ...props.task().contents, ...value },
    });
  const dateDefaults = createTemplateDateDefaults({
    anchor: props.projectStart,
    dueFromApplyDate: true,
    initial: {
      dates: props.task().contents.dates,
      appliedAt: props.projectStart().toISOString(),
    },
    timeZone: () => zone,
    read: dates,
    write: () => changeContents({ dates: dateDefaults.dates() }),
  });
  const items = () =>
    props.session.taskTemplates.items().map((template) => ({
      key: template.id,
      label: template.name,
      shared: Boolean(template.teamId),
      select: () => {
        const contents = structuredClone(unwrap(template.contents));
        if (!contents.title?.trim())
          contents.title = props.task().contents.title;
        dateDefaults.restore({
          dates: contents.dates,
          appliedAt: props.projectStart().toISOString(),
        });
        props.onChange({
          ...props.task(),
          contents,
          taskTemplate: { id: template.id, name: template.name },
          unavailableReference: false,
        });
      },
    }));
  const missingReference = () =>
    props.task().taskTemplate &&
    !props.session.taskTemplates.loading() &&
    !props.session.taskTemplates.error() &&
    !items().some((item) => item.key === props.task().taskTemplate?.id);
  const save = (property: Property, value: PropertyApiValues) => {
    if (
      property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.AGENT &&
      value.valueType === 'ENTITY'
    ) {
      props.onChange({
        ...props.task(),
        agentId: value.refs?.[0]?.entity_id,
      });
      return;
    }
    if (
      property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.ASSIGNEES &&
      value.valueType === 'ENTITY'
    ) {
      const userId = value.refs?.[0]?.entity_id;
      props.onChange({
        ...props.task(),
        assignee: userId ? { kind: 'person', userId } : { kind: 'unassigned' },
      });
      return;
    }
    changeContents({
      propertyIds: [
        ...new Set([
          ...props.task().contents.propertyIds,
          property.propertyDefinitionId,
        ]),
      ],
      propertyDefaults: {
        ...props.task().contents.propertyDefaults,
        [property.propertyDefinitionId]: value,
      },
    });
  };
  const propertyValue = (property: Property) => {
    const field = dateFieldOf(property.propertyDefinitionId);
    if (field)
      return withProjectPropertyValue(property, {
        valueType: 'DATE',
        value: dates()[field],
      });
    if (property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.AGENT) {
      const agentId = props.task().agentId;
      return withProjectPropertyValue(property, {
        valueType: 'ENTITY',
        refs: agentId ? [{ entity_type: 'USER', entity_id: agentId }] : [],
      });
    }
    if (property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.ASSIGNEES) {
      const assignee = props.task().assignee;
      return withProjectPropertyValue(property, {
        valueType: 'ENTITY',
        refs:
          assignee.kind === 'person'
            ? [{ entity_type: 'USER', entity_id: assignee.userId }]
            : [],
      });
    }
    return withProjectPropertyValue(
      property,
      props.task().contents.propertyDefaults[property.propertyDefinitionId]
    );
  };
  // A starter task's agent is its own setting: its pill ends the row.
  const agentProperty = () =>
    props.session
      .taskProperties()
      .find(
        (property) =>
          property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.AGENT
      ) ?? buildAgentDefaultProperty();
  const shownProperties = () =>
    props.session.taskProperties().filter((property) => {
      const id = property.propertyDefinitionId;
      if (id === SYSTEM_PROPERTY_IDS.AGENT) return false;
      if (id === SYSTEM_PROPERTY_IDS.ASSIGNEES)
        return props.task().assignee.kind === 'person';
      return (
        id === SYSTEM_PROPERTY_IDS.START_DATE ||
        id === SYSTEM_PROPERTY_IDS.DUE_DATE ||
        id === SYSTEM_PROPERTY_IDS.STATUS ||
        id === SYSTEM_PROPERTY_IDS.PRIORITY ||
        props.task().contents.propertyIds.includes(id)
      );
    });
  return (
    <>
      <TemplateSelector
        open={pickerOpen()}
        onOpenChange={setPickerOpen}
        disabled={props.session.saving()}
        items={items()}
        loading={props.session.taskTemplates.loading()}
        error={props.session.taskTemplates.error()}
        selectedKey={props.task().taskTemplate?.id ?? 'none'}
        selectedLabel={
          props.task().taskTemplate?.name ??
          t('create.projectTemplateInlineTask')
        }
        teamName={props.session.team()?.name ?? ''}
        dirty={false}
        pending={props.session.saving()}
        onSelectNone={() =>
          props.onChange({ ...props.task(), taskTemplate: undefined })
        }
        onRetry={() =>
          fireAndForget(
            props.session.taskTemplates.refresh(),
            'project-templates'
          )
        }
        labels={{ none: t('create.projectTemplateInlineTask') }}
      />
      <Show when={missingReference()}>
        <p class="text-xs text-ink-muted">
          {t('create.projectTemplateMissingReference')}
        </p>
      </Show>
      <Show when={props.task().taskTemplate}>
        <p class="text-xs text-ink-muted">
          {t('create.projectTemplateFallbackFields')}
        </p>
      </Show>
      <TextField
        value={props.task().contents.descriptionMarkdown}
        onChange={(descriptionMarkdown) =>
          changeContents({ descriptionMarkdown })
        }
        disabled={props.session.saving()}
      >
        <TextField.TextArea
          aria-label={t('create.projectTemplateTaskDescription')}
          placeholder={t('create.projectTemplateTaskDescription')}
          autoResize
        />
      </TextField>
      <div class="flex flex-wrap items-center gap-2">
        <Dropdown>
          <Dropdown.Trigger variant="secondary" size="xs">
            {t('create.projectTemplateAssignee')}
          </Dropdown.Trigger>
          <Dropdown.Content>
            <Dropdown.Item
              onSelect={() =>
                props.onChange({
                  ...props.task(),
                  assignee: { kind: 'unassigned' },
                })
              }
            >
              {t('create.projectTemplateUnassigned')}
            </Dropdown.Item>
            <Dropdown.Item
              onSelect={() =>
                props.onChange({ ...props.task(), assignee: { kind: 'lead' } })
              }
            >
              {t('create.projectTemplateProjectLead')}
            </Dropdown.Item>
            <Dropdown.Item
              onSelect={() =>
                props.onChange({
                  ...props.task(),
                  assignee: { kind: 'person', userId: '' },
                })
              }
            >
              {t('create.projectTemplateFixedPerson')}
            </Dropdown.Item>
          </Dropdown.Content>
        </Dropdown>
        <span class="text-xs text-ink-muted">
          {props.task().assignee.kind === 'lead'
            ? t('create.projectTemplateProjectLead')
            : props.task().assignee.kind === 'unassigned'
              ? t('create.projectTemplateUnassigned')
              : ''}
        </span>
        <Key each={shownProperties()} by="propertyDefinitionId">
          {(definition) => {
            const property = () => propertyValue(definition());
            const dated = () => {
              const value = property();
              const field = dateFieldOf(value.propertyDefinitionId);
              return isDateProperty(value) && field
                ? { value, field }
                : undefined;
            };
            return (
              <Show
                when={dated()}
                fallback={
                  <PropertyValuePill
                    property={property()}
                    variant="secondary"
                    size="xs"
                    canEdit={!props.session.saving()}
                    onSave={async (value, next) => save(value, next)}
                  />
                }
              >
                {(date) => (
                  <TemplateDatePill
                    property={date().value}
                    field={date().field}
                    defaults={dateDefaults}
                    anchorLabel={t('create.projectTemplateProjectStart')}
                    disabled={props.session.saving()}
                  />
                )}
              </Show>
            );
          }}
        </Key>
        <PropertyValuePill
          property={propertyValue(agentProperty())}
          variant="secondary"
          size="xs"
          canEdit={!props.session.saving()}
          onSave={async (value, next) => save(value, next)}
        />
        <Dropdown>
          <Dropdown.Trigger
            variant="secondary"
            size="xs"
            disabled={
              props.session.saving() ||
              props.task().contents.propertyIds.length >= 64
            }
          >
            {t('create.projectTemplateAddField')}
          </Dropdown.Trigger>
          <Dropdown.Content>
            <For
              each={props.session
                .taskProperties()
                .filter(
                  (property) =>
                    !shownProperties().some(
                      (shown) =>
                        shown.propertyDefinitionId ===
                        property.propertyDefinitionId
                    ) &&
                    property.propertyDefinitionId !==
                      SYSTEM_PROPERTY_IDS.ASSIGNEES &&
                    property.propertyDefinitionId !== SYSTEM_PROPERTY_IDS.AGENT
                )}
            >
              {(property) => (
                <Dropdown.Item
                  onSelect={() =>
                    changeContents({
                      propertyIds: [
                        ...props.task().contents.propertyIds,
                        property.propertyDefinitionId,
                      ],
                    })
                  }
                >
                  {property.displayName}
                </Dropdown.Item>
              )}
            </For>
          </Dropdown.Content>
        </Dropdown>
      </div>
    </>
  );
}
