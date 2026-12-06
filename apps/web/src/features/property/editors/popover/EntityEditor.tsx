import { openAgentsPage } from '@app/features/agents-view/primitives/open-page';
import { useProjectPropertyCreation } from '@app/features/projects/project-property-creation';
import { t } from '@app/lib/i18n';
import { PickerSheet } from '@components/app/mobile/PickerSheet';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useHoldParentHoverCardOpen } from '@core/component/HoverCard';
import { isCodexBotId } from '@core/constant/codexAgent';
import { isCursorBotId } from '@core/constant/cursorAgent';
import { isMacroNewId } from '@core/constant/macroNew';
import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { lazyNamed } from '@core/util/lazyNamed';
import { SYSTEM_PROPERTY_IDS } from '@property/constants';
import { useMaybePropertiesContext } from '@property/context/PropertiesContext';
import { copyEntityReferences } from '@property/utils/copy-entity-references';
import {
  entityReferencesToIdSet,
  updateEntityReferences,
} from '@property/utils/entityConversion';
import { useTeamMembers } from '@queries/team/members';
import type { EntityReference } from '@service-properties/generated/schemas/entityReference';
import type { EntityType } from '@service-properties/generated/schemas/entityType';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  getOwner,
  type Owner,
  Show,
  Suspense,
} from 'solid-js';
import {
  agentIdOf,
  agentValue,
  needsProjectAgentConfirm,
  nextAgent,
  peopleRefs,
  peopleValue,
} from '../../agent-field/agent-field';
import {
  type AgentField,
  useAgentField,
} from '../../agent-field/agent-field-context';
import { confirmProjectAgent } from '../../agent-field/confirm-project-agent';
import { useProperty } from '../../core/context';
import { useAgentAssignees } from '../../queries/agent-assignees';
import type { EntityProperty, Property, PropertyApiValues } from '../../types';
import { isEntityProperty } from '../../utils';
import { PickerRowsSkeleton } from '../picker-skeleton';
import {
  assigneeOptions,
  pickedOutsiders,
  sameOptions,
} from '../selectors/assignee-options';
import { useQuickAccessEntities } from '../selectors/entityUtils';
import {
  outsideTeamEntity,
  useOutsideAssignees,
} from '../selectors/outside-assignees';
import { PropertyEntitySelector } from '../selectors/PropertyEntitySelector';
import type {
  AgentSlot,
  CreatedEntity,
  EntityPickerOptions,
} from '../selectors/types';
import { EditorPopover } from './EditorPopover';

const TaskShareInvite = lazyNamed(
  () => import('./task-share-invite'),
  'TaskShareInvite'
);

type EntityEditorProps = {
  /**
   * Owning entity context for the property — used by PropertyEntitySelector
   * to filter the current entity out of the picker. Omit when no self-filter
   * is needed (e.g. composer with no entity yet).
   */
  selfFilter?: { entityType: EntityType; blockId?: string };
  /** Set when one control edits several properties. */
  entityPicker?: EntityPickerOptions;
};

type EntityEditorBodyProps = EntityEditorProps & {
  /**
   * The editor's owner, which outlives each opening; a composer the picker
   * opens belongs to it.
   */
  dialogOwner: Owner | null;
  /** Invites an address with no Macro account to the item through Share. */
  invite?: (email: string) => void;
  /**
   * The item's Assignees and Agent, which an Assignees or Agent property's
   * editor edits together as the People-and-Agents menu.
   */
  agentField?: AgentField;
};

/**
 * Share's invite for an address with no Macro account, offered while the
 * editor is on a task that exists. Its Share opens beside the picker once
 * the picker has closed (a popover saves first), and a hover card showing
 * the task stays open until Share opens, since the invite belongs to it.
 */
function createTaskInvite(selfFilter: () => EntityEditorProps['selfFilter']) {
  const ctx = useProperty();
  const [invitee, setInvitee] = createSignal<string>();
  useHoldParentHoverCardOpen(() => invitee() !== undefined);
  const taskId = () => {
    const filter = selfFilter();
    return filter?.entityType === 'TASK' ? filter.blockId : undefined;
  };
  const openInvitee = () => (ctx.editorOpen() ? undefined : invitee());
  const Launcher = () => (
    <Show when={taskId()}>
      {(id) => (
        <Show when={openInvitee()} keyed>
          {(email) => (
            <Suspense fallback={null}>
              <TaskShareInvite
                taskId={id()}
                email={email}
                onDone={() => setInvitee(undefined)}
                returnFocus={ctx.restoreFocus}
              />
            </Suspense>
          )}
        </Show>
      )}
    </Show>
  );
  // A repeat invite of the same address reopens Share.
  const invite = (email: string) => {
    setInvitee(undefined);
    setInvitee(email);
  };
  return {
    invite: () => (taskId() ? invite : undefined),
    Launcher,
  };
}

/**
 * Popover dropdown for ENTITY properties. Wraps PropertyEntitySelector;
 * saves accumulated selection on close.
 */
export function EntityEditor(props: EntityEditorProps) {
  const agentField = useAgentField();
  const ctx = useProperty();
  const owner = getOwner();
  const taskInvite = createTaskInvite(() => props.selfFilter);
  return (
    <>
      <Show when={ctx.editorOpen() && isEntityProperty(ctx.property())}>
        <EntityEditorBody
          selfFilter={props.selfFilter}
          entityPicker={props.entityPicker}
          dialogOwner={owner}
          invite={taskInvite.invite()}
          agentField={agentField}
        />
      </Show>
      <taskInvite.Launcher />
    </>
  );
}

/**
 * The staged selection for an ENTITY property, saved by `closeAndSave`. A
 * component calls it when its editor opens, so each opening starts from the
 * saved value.
 */
function createEntityEditorDraft(): EntityEditorDraft {
  const ctx = useProperty();
  const property = ctx.property() as EntityProperty;
  const initialRefs = copyEntityReferences(property.value ?? []);
  const [selectedRefs, setSelectedRefs] =
    createSignal<EntityReference[]>(initialRefs);
  const [dirty, setDirty] = createSignal(false);
  const [picked, setPicked] = createSignal<
    readonly { id: string; name: string }[]
  >([]);

  const closeAndSave = async () => {
    if (dirty() && !sameRefs(selectedRefs(), initialRefs)) {
      const refs = selectedRefs();
      const apiValues: PropertyApiValues = {
        valueType: 'ENTITY',
        refs: refs.length > 0 ? refs : null,
      };
      try {
        await ctx.onSave?.(
          property,
          apiValues,
          new Map(picked().map(({ id, name }) => [id, name]))
        );
      } catch {
        // mutation onError owns toast
      }
    }
    ctx.closeEditor();
  };

  return {
    property,
    selectedRefs,
    /** The names the picker showed for the people and items picked. */
    picked,
    select: (
      refs: EntityReference[],
      named: readonly { id: string; name: string }[] = []
    ) => {
      if (named.length > 0) {
        setPicked((previous) => [
          ...previous.filter(({ id }) => !named.some((n) => n.id === id)),
          ...named,
        ]);
      }
      setSelectedRefs(refs);
      setDirty(true);
    },
    closeAndSave,
  };
}

/** The staged picks an entity editor saves on close. */
type EntityEditorDraft = {
  property: EntityProperty;
  /** The references the picker shows selected: people, in the combined menu. */
  selectedRefs: Accessor<EntityReference[]>;
  picked: Accessor<readonly { id: string; name: string }[]>;
  select: (
    refs: EntityReference[],
    named?: readonly { id: string; name: string }[]
  ) => void;
  closeAndSave: () => Promise<void>;
  /** The item's one agent, staged apart from the people, in the combined menu. */
  agent?: {
    id: Accessor<string | undefined>;
    toggle: (agent: { id: string; name: string }) => void;
  };
};

/** The system agents everyone has: Macro's session agent, Cursor, Codex. */
function isBuiltInAgentId(id: string) {
  return isMacroNewId(id) || isCursorBotId(id) || isCodexBotId(id);
}

function isAgentFieldProperty(definitionId: string) {
  return (
    definitionId === SYSTEM_PROPERTY_IDS.ASSIGNEES ||
    definitionId === SYSTEM_PROPERTY_IDS.AGENT
  );
}

/**
 * The People-and-Agents menu's draft, opened from either Assignees or Agent:
 * people go to Assignees and the one agent to Agent, each saved only when it
 * changed. Giving a project an agent asks first (`confirmProjectAgent`), once
 * the menu has closed; declining keeps the project's agent as it was.
 */
function createPeopleAndAgentDraft(
  field: AgentField,
  dialogOwner: Owner | null
): EntityEditorDraft {
  const ctx = useProperty();
  const opened = ctx.property() as EntityProperty;
  const openedFromAgent =
    opened.propertyDefinitionId === SYSTEM_PROPERTY_IDS.AGENT;
  const assignees = (
    openedFromAgent ? field.assignees() : opened
  ) as EntityProperty;
  const agentProperty = openedFromAgent ? opened : field.agent();
  const initialPeople = peopleRefs(copyEntityReferences(assignees.value ?? []));
  const initialAgent = agentIdOf(agentProperty);
  const [people, setPeople] = createSignal<EntityReference[]>(initialPeople);
  const [agent, setAgent] = createSignal(initialAgent);
  const [picked, setPicked] = createSignal<
    readonly { id: string; name: string }[]
  >([]);
  const remember = (named: readonly { id: string; name: string }[]) => {
    if (named.length === 0) return;
    setPicked((previous) => [
      ...previous.filter(({ id }) => !named.some((n) => n.id === id)),
      ...named,
    ]);
  };
  const names = () => new Map(picked().map(({ id, name }) => [id, name]));
  // The property the editor opened on shows its pick at once through its
  // root; the other saves through the item's handler.
  const saveTo = (property: Property, value: PropertyApiValues) =>
    property.propertyDefinitionId === opened.propertyDefinitionId
      ? (ctx.onSave?.(property, value, names()) ?? Promise.resolve())
      : field.save(property, value);

  const saveAgent = async (next: string | undefined) => {
    const project = field.project?.();
    const change = {
      entityType: field.entityType,
      before: initialAgent,
      after: next,
    };
    // Counting reads the server, so only a change that may ask counts.
    const taskCount =
      project && needsProjectAgentConfirm({ ...change, taskCount: undefined })
        ? await project.taskCount()
        : undefined;
    if (needsProjectAgentConfirm({ ...change, taskCount })) {
      const agentName =
        picked().find(({ id }) => id === next)?.name ?? t('agentField.agent');
      const confirmed = await confirmProjectAgent(
        {
          agentName,
          projectName: project?.name ?? '',
          taskCount,
        },
        dialogOwner
      );
      if (!confirmed) return;
    }
    await saveTo(agentProperty, agentValue(next));
  };

  // One opening saves once, however many ways it is closed.
  let saved = false;
  const closeAndSave = async () => {
    if (saved) return;
    saved = true;
    const saves: Promise<void>[] = [];
    if (!sameRefs(people(), initialPeople)) {
      saves.push(saveTo(assignees, peopleValue(people())));
    }
    const next = agent();
    ctx.closeEditor();
    if (next !== initialAgent) saves.push(saveAgent(next));
    try {
      await Promise.all(saves);
    } catch {
      // mutation onError owns toast
    }
  };

  return {
    property: assignees,
    selectedRefs: people,
    picked,
    select: (refs, named = []) => {
      remember(named);
      setPeople(peopleRefs(refs));
    },
    closeAndSave,
    agent: {
      id: agent,
      toggle: (picked) => {
        remember([picked]);
        setAgent((current) => nextAgent(current, picked.id));
      },
    },
  };
}

function sameRefs(
  a: readonly EntityReference[],
  b: readonly EntityReference[]
) {
  return (
    a.length === b.length &&
    a.every((left) =>
      b.some(
        (right) =>
          left.entity_id === right.entity_id &&
          left.entity_type === right.entity_type
      )
    )
  );
}

/** The draft for the editor's property: the combined menu's where it applies. */
function createDraft(props: EntityEditorBodyProps): EntityEditorDraft {
  const ctx = useProperty();
  const field = props.agentField;
  if (field && isAgentFieldProperty(ctx.property().propertyDefinitionId)) {
    return createPeopleAndAgentDraft(field, props.dialogOwner);
  }
  return createEntityEditorDraft();
}

/** The entity picker over a draft, with the project-agents note. */
function EntityEditorSelector(
  props: EntityEditorBodyProps & {
    draft: EntityEditorDraft;
    /** Fill a sized container, such as a sheet, rather than a popover's height. */
    fillHeight?: boolean;
    /** Escape in the search; saves the draft when absent, as a popover does. */
    onCancel?: () => void;
  }
) {
  const propertiesContext = useMaybePropertiesContext();
  const property = props.draft.property;
  const ctx = useProperty();
  const layout = useSplitLayout();
  const agentDraft = props.draft.agent;
  const openedOn = ctx.property().propertyDefinitionId;
  // Agent alone (a list's Agent cell) lists only agents; Assignees alone lists
  // only people. Together they are the People-and-Agents menu.
  const agentOnly = !agentDraft && openedOn === SYSTEM_PROPERTY_IDS.AGENT;
  const isAssignees =
    property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.ASSIGNEES;
  const listsAgents = !!agentDraft || agentOnly;
  createEffect(() => {
    if (!isAssignees) return;
    propertiesContext?.retainAssignees(
      props.draft.selectedRefs().map((ref) => ref.entity_id)
    );
  });
  const agents = useAgentAssignees(() => listsAgents);
  const team = useTeamMembers(() => isAssignees);
  const outside = useOutsideAssignees({
    enabled: () => isAssignees,
    entity: () => outsideTeamEntity(props.selfFilter),
    team,
  });
  const viewerId = useUserId();
  const { items: people } = useQuickAccessEntities(() => 'USER');
  const named = () => [
    ...people().map((item) => item.data),
    ...outside.named(),
  ];
  const users = createMemo(
    () => {
      if (agentOnly) return agents();
      if (!isAssignees) return team.users();
      const picked = pickedOutsiders(props.draft.picked(), {
        team: team.users(),
        viewerId: viewerId(),
      });
      return assigneeOptions({
        team: team.users(),
        agents: agentDraft ? agents() : [],
        outsideIds: [...outside.ids(), ...picked.map((user) => user.id)],
        named: [...named(), ...picked],
        retainedIds: propertiesContext?.retainedAssigneeIds() ?? [],
        viewerId: viewerId(),
      });
    },
    undefined,
    // A pick that lists nobody new keeps the rows in place.
    { equals: sameOptions }
  );
  const showRosterStatus = () => {
    if (!isAssignees) return false;

    return team.isLoading() || team.isError();
  };

  const agentSlot: AgentSlot | undefined = agentDraft && {
    selected: () => {
      const id = agentDraft.id();
      if (!id) return undefined;
      const name =
        agents().find((agent) => agent.id === id)?.name ??
        props.draft.picked().find((picked) => picked.id === id)?.name ??
        t('agentField.agent');
      return { id, name };
    },
    toggle: agentDraft.toggle,
    // Built-in agents are everyone's; the setup is for one of your own.
    hasOwnAgents: () => agents().some((agent) => !isBuiltInAgentId(agent.id)),
    createAgent: () =>
      openAgentsPage(layout, 'agents', { createAgentKind: 'agent' }),
    startAtAgents: openedOn === SYSTEM_PROPERTY_IDS.AGENT,
  };

  // A task's Project picker can create the project it needs. One the
  // composer creates arrives after the picker closed, so it saves directly.
  const saveCreated = async (project: CreatedEntity) => {
    try {
      await ctx.onSave?.(
        ctx.property(),
        {
          valueType: 'ENTITY',
          refs: [{ entity_id: project.id, entity_type: project.entity_type }],
        },
        new Map([[project.id, project.name]])
      );
    } catch {
      // mutation onError owns toast
    }
  };
  const creation =
    property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.PROJECT &&
    !props.entityPicker
      ? useProjectPropertyCreation({
          owner: props.dialogOwner,
          onComposerCreated: (project) =>
            fireAndForget(saveCreated(project), 'property-editor'),
        })
      : undefined;

  return (
    <>
      <Suspense
        fallback={<PickerRowsSkeleton label="Loading options" search />}
      >
        <PropertyEntitySelector
          config={{
            isMultiSelect: property.isMultiSelect,
            placeholder:
              props.entityPicker?.placeholder ??
              (agentDraft
                ? t('agentField.searchPeopleAndAgents')
                : `${ctx.property().isMultiSelect ? 'Add' : 'Change'} ${ctx.property().displayName.toLowerCase()}...`),
            emptyMessage: props.entityPicker?.emptyMessage,
            specificEntityType:
              props.entityPicker?.entityTypes ?? property.specificEntityType,
            selfFilter: props.selfFilter,
            users: isAssignees || agentOnly ? users : undefined,
            agentSlot,
            addressLookup: isAssignees ? { invite: props.invite } : undefined,
            outsideTeam: isAssignees ? outside.isOutside : undefined,
            fillHeight: props.fillHeight,
            creation,
          }}
          emptyState={showRosterStatus() ? null : undefined}
          selectedOptions={() =>
            entityReferencesToIdSet(props.draft.selectedRefs())
          }
          setSelectedOptions={(newOptions, entityInfo) => {
            if (isAssignees) {
              const before = entityReferencesToIdSet(
                props.draft.selectedRefs()
              );
              outside.remember([...newOptions].filter((id) => !before.has(id)));
            }
            props.draft.select(
              updateEntityReferences(
                props.draft.selectedRefs(),
                newOptions,
                entityInfo
              ),
              entityInfo
            );
          }}
          onClose={props.draft.closeAndSave}
          onCancel={props.onCancel}
        />
      </Suspense>
      <Show when={isAssignees && team.isLoading()}>
        <PickerRowsSkeleton
          label={t('viewMenus.loadingTeamMembers')}
          leading="avatar"
          count={3}
        />
      </Show>
      <Show when={isAssignees && team.isError()}>
        <div role="status" class="shrink-0 px-3 py-2 text-sm text-ink-muted">
          {t('viewMenus.teamMembersUnavailable')}
        </div>
      </Show>
      <Show
        when={
          listsAgents &&
          (props.agentField?.entityType ?? props.selfFilter?.entityType) ===
            'INITIATIVE'
        }
      >
        <p class="border-t border-edge-muted px-3 py-2 text-xs text-ink-muted">
          {t('agentField.projectNote')}
        </p>
      </Show>
    </>
  );
}

function EntityEditorBody(props: EntityEditorBodyProps) {
  const draft = createDraft(props);
  return (
    <EditorPopover
      onClose={draft.closeAndSave}
      // The People-and-Agents menu says what each agent does beside its name.
      class={draft.agent ? 'w-80 max-w-80' : undefined}
    >
      <EntityEditorSelector
        selfFilter={props.selfFilter}
        entityPicker={props.entityPicker}
        dialogOwner={props.dialogOwner}
        invite={props.invite}
        agentField={props.agentField}
        draft={draft}
      />
    </EditorPopover>
  );
}

/**
 * ENTITY properties in a `PickerSheet` stacked over a touch sheet: picks stay
 * a draft until Done, and Cancel drops them. A single-choice picker applies
 * its pick at once.
 */
export function EntitySheetEditor(props: EntityEditorProps) {
  const ctx = useProperty();
  const owner = getOwner();
  const taskInvite = createTaskInvite(() => props.selfFilter);
  const agentField = useAgentField();
  return (
    <>
      <Show when={isEntityProperty(ctx.property())}>
        <PickerSheet.Root open={ctx.editorOpen()} onCancel={ctx.closeEditor}>
          <EntitySheetBody
            selfFilter={props.selfFilter}
            entityPicker={props.entityPicker}
            dialogOwner={owner}
            invite={taskInvite.invite()}
            agentField={agentField}
          />
        </PickerSheet.Root>
      </Show>
      <taskInvite.Launcher />
    </>
  );
}

function EntitySheetBody(props: EntityEditorBodyProps) {
  const ctx = useProperty();
  const draft = createDraft(props);
  return (
    <>
      <PickerSheet.Header
        title={
          draft.agent
            ? t('agentField.peopleAndAgents')
            : draft.property.displayName
        }
        onDone={() => fireAndForget(draft.closeAndSave(), 'property-editor')}
      />
      <PickerSheet.Body>
        <EntityEditorSelector
          selfFilter={props.selfFilter}
          entityPicker={props.entityPicker}
          dialogOwner={props.dialogOwner}
          invite={props.invite}
          agentField={props.agentField}
          draft={draft}
          fillHeight
          onCancel={ctx.closeEditor}
        />
      </PickerSheet.Body>
    </>
  );
}
