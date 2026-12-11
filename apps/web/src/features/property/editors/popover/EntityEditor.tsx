import { openAgentsPage } from '@app/features/agents-view/primitives/open-page';
import { useProjectPropertyCreation } from '@app/features/projects/project-property-creation';
import { t } from '@app/lib/i18n';
import { PickerSheet } from '@components/app/mobile/PickerSheet';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { PopupPreview } from '@core/component/DocumentPreview';
import {
  HoverCard,
  useHoldParentHoverCardOpen,
} from '@core/component/HoverCard';
import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { lazyNamed } from '@core/util/lazyNamed';
import { catchToResult } from '@core/util/result';
import type { Span } from '@macro-inc/observability';
import { SYSTEM_PROPERTY_IDS } from '@property/constants';
import { useMaybePropertiesContext } from '@property/context/PropertiesContext';
import { copyEntityReferences } from '@property/utils/copy-entity-references';
import {
  entityReferencesToIdSet,
  updateEntityReferences,
} from '@property/utils/entityConversion';
import type { TaskStatusCategories } from '@property/utils/task-status';
import { fetchEntityProperties } from '@queries/properties/entity';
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
  onCleanup,
  Show,
  Suspense,
} from 'solid-js';
import {
  agentAssigneeHost,
  agentRowHint,
  isAgentAssigneeId,
  withOneAgentPicked,
} from '../../agent-assignee/agent-assignee';
import { useProjectAgentGuard } from '../../agent-assignee/project-agent-guard';
import { useProperty } from '../../core/context';
import { useAssignableAgents } from '../../queries/agent-assignees';
import type { EntityProperty, PropertyApiValues } from '../../types';
import { isEntityProperty } from '../../utils';
import { PickerRowsSkeleton } from '../picker-skeleton';
import {
  assigneeOptions,
  pickedOutsiders,
  sameOptions,
} from '../selectors/assignee-options';
import {
  type CombinedEntity,
  getEntityType,
  useQuickAccessEntities,
} from '../selectors/entityUtils';
import {
  outsideTeamEntity,
  useOutsideAssignees,
} from '../selectors/outside-assignees';
import { getEntityName } from '../selectors/PropertyEntityRow';
import { PropertyEntitySelector } from '../selectors/PropertyEntitySelector';
import type {
  AgentSectionConfig,
  CreatedEntity,
  EntityPickerOptions,
} from '../selectors/types';
import { EditorPopover } from './EditorPopover';
import { withInvitee } from './invitee';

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
  /** Excludes additional picker choices without changing staged references. */
  excludedIds?: Accessor<ReadonlySet<string>>;
  /** Authorized status catalog snapshot, when available. */
  statusCategories?: Accessor<TaskStatusCategories>;
};

type EntityEditorBodyProps = EntityEditorProps & {
  /**
   * The editor's owner, which outlives each opening; a composer the picker
   * opens belongs to it.
   */
  dialogOwner: Owner | null;
  /** Invites an address with no Macro account to the item through Share. */
  invite?: (email: string) => void;
};

/**
 * Share's invite for an address with no Macro account, offered while the
 * editor is on a task that exists. Its Share opens beside the picker once
 * the picker has closed (a popover saves first), and a hover card showing
 * the task stays open until Share opens, since the invite belongs to it.
 * Once Share reaches the address it joins the task's assignees under the id
 * its account will have, so signing up makes them a full assignee.
 */
function createTaskInvite(selfFilter: () => EntityEditorProps['selfFilter']) {
  const ctx = useProperty();
  let open = true;
  onCleanup(() => {
    open = false;
  });
  // Share reports its send after its messages go out, and a hover card's
  // Share can do so after this editor is gone. Its property read then keeps
  // the value it had, so the task's current one is read again; the
  // picker's own save went out before Share opened. The save still reaches
  // the server.
  const currentProperty = async (taskId: string) => {
    const last = ctx.property();
    if (open || !last) return last;
    const properties = await fetchEntityProperties('TASK', taskId);
    return properties.find(
      (property) => property.propertyDefinitionId === last.propertyDefinitionId
    );
  };
  const assign = (taskId: string, email: string, parent: Span) =>
    parent.span('tasks.assign_invitee', async (span) => {
      span.setAttr('task.id', taskId);
      span.setAttr('assign.editor_open', open);
      const save = ctx.onSave;
      const current = await catchToResult(() => currentProperty(taskId));
      if (current.isErr()) {
        span.setAttr('assign.outcome', 'failed');
        span.error('Reading the task to assign the invitee failed');
        return;
      }
      const property = current.value;
      if (!property || !isEntityProperty(property) || !save) {
        span.setAttr('assign.outcome', 'not_editable');
        return;
      }
      const refs = withInvitee(
        copyEntityReferences(property.value ?? []),
        email
      );
      if (!refs) {
        span.setAttr('assign.outcome', 'already_assigned');
        return;
      }
      const saved = await catchToResult(() =>
        save(property, { valueType: 'ENTITY', refs })
      );
      if (saved.isErr()) {
        // Root and the normalized cache drop the failed pick; mutation onError owns feedback.
        span.setAttr('assign.outcome', 'failed');
        span.error('Assigning the invitee failed');
        return;
      }
      span.setAttr('assign.outcome', 'assigned');
    });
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
          {(email) => {
            // Share can report its send after this editor is gone.
            const task = id();
            return (
              <Suspense fallback={null}>
                <TaskShareInvite
                  taskId={task}
                  email={email}
                  onInvited={(span) =>
                    fireAndForget(assign(task, email, span), 'property-editor')
                  }
                  onDone={() => setInvitee(undefined)}
                  returnFocus={ctx.restoreFocus}
                />
              </Suspense>
            );
          }}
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
  const ctx = useProperty();
  const owner = getOwner();
  const taskInvite = createTaskInvite(() => props.selfFilter);
  return (
    <>
      <Show when={ctx.editorOpen() && isEntityProperty(ctx.property())}>
        <EntityEditorBody
          selfFilter={props.selfFilter}
          entityPicker={props.entityPicker}
          excludedIds={props.excludedIds}
          statusCategories={props.statusCategories}
          dialogOwner={owner}
          invite={taskInvite.invite()}
        />
      </Show>
      <taskInvite.Launcher />
    </>
  );
}

/**
 * Asked before a draft saves, with the value it would save; false keeps the
 * saved value. It reads the open editor's state before its first `await`,
 * since the editor closes then. A project's Assignees ask before a new agent
 * joins.
 */
type DraftSaveGuard = (
  before: readonly EntityReference[],
  after: readonly EntityReference[]
) => Promise<boolean>;

/**
 * The staged selection for an ENTITY property, saved by `closeAndSave`. A
 * component calls it when its editor opens, so each opening starts from the
 * saved value.
 */
function createEntityEditorDraft() {
  const ctx = useProperty();
  const property = ctx.property() as EntityProperty;
  const initialRefs = copyEntityReferences(property.value ?? []);
  const [selectedRefs, setSelectedRefs] =
    createSignal<EntityReference[]>(initialRefs);
  const [dirty, setDirty] = createSignal(false);
  const [picked, setPicked] = createSignal<
    readonly { id: string; name: string }[]
  >([]);
  let guard: DraftSaveGuard | undefined;

  const refsEqual = (a: EntityReference[], b: EntityReference[]) => {
    if (a.length !== b.length) return false;
    return a.every((aRef) =>
      b.some(
        (bRef) =>
          aRef.entity_id === bRef.entity_id &&
          aRef.entity_type === bRef.entity_type
      )
    );
  };

  const closeAndSave = async () => {
    // Snapshot before dismissal unmounts the draft. Never let a settled save close a newer picker.
    const changed = dirty() && !refsEqual(selectedRefs(), initialRefs);
    const refs = copyEntityReferences(selectedRefs());
    const pickedNames = new Map(picked().map(({ id, name }) => [id, name]));
    // The guard reads what it needs while the editor is open; the editor
    // then closes before any question, which it would sit under.
    const answer = changed ? guard?.(initialRefs, refs) : undefined;
    setDirty(false);
    ctx.closeEditor();
    if (!changed) return;
    if (answer && !(await answer)) return;
    const apiValues: PropertyApiValues = {
      valueType: 'ENTITY',
      refs: refs.length > 0 ? refs : null,
    };
    try {
      await ctx.onSave?.(property, apiValues, pickedNames);
    } catch {
      // Root and the normalized cache drop the failed pick; mutation onError owns feedback.
    }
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
    /** Sets the question asked before the draft saves. */
    guardSave: (next: DraftSaveGuard | undefined) => {
      guard = next;
    },
  };
}

type EntityEditorDraft = ReturnType<typeof createEntityEditorDraft>;

/**
 * A task's or project's Assignees (or a composer's, with no item yet) list
 * agents in their own section and hold at most one.
 */
function listsAgents(
  property: EntityProperty,
  selfFilter: EntityEditorProps['selfFilter']
): boolean {
  return (
    property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.ASSIGNEES &&
    (!selfFilter || agentAssigneeHost(selfFilter.entityType) !== undefined)
  );
}

/** The entity picker over a draft, with the project-agents note. */
function EntityEditorSelector(
  props: EntityEditorBodyProps & {
    draft: EntityEditorDraft;
    /** Fill a sized container, such as a sheet, rather than a popover's height. */
    fillHeight?: boolean;
    /** Escape in the search; saves the draft when absent, as a popover does. */
    onCancel?: () => void;
    onHighlightedEntity?: (entity: CombinedEntity | undefined) => void;
  }
) {
  const propertiesContext = useMaybePropertiesContext();
  const property = props.draft.property;

  const isAssignees =
    property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.ASSIGNEES;
  createEffect(() => {
    if (!isAssignees) return;
    propertiesContext?.retainAssignees(
      props.draft.selectedRefs().map((ref) => ref.entity_id)
    );
  });
  const host = agentAssigneeHost(props.selfFilter?.entityType);
  const withAgents = listsAgents(property, props.selfFilter);
  const assignable = useAssignableAgents(() => isAssignees);
  const agents = assignable.agents;
  const ownAgents = assignable.own;
  // Opened from Assign to agent: the menu lists agents alone.
  const agentsOnly =
    withAgents && useProperty().editorSection() === 'agents-only';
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
      if (!isAssignees) return team.users();
      if (agentsOnly) return [...agents()];
      const picked = pickedOutsiders(props.draft.picked(), {
        team: team.users(),
        viewerId: viewerId(),
      });
      return assigneeOptions({
        team: team.users(),
        agents: agents(),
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
  const ctx = useProperty();
  const agentMenu = createAgentMenu({
    enabled: withAgents,
    agentsOnly,
    host,
    selfFilter: props.selfFilter,
    dialogOwner: props.dialogOwner,
    draft: props.draft,
    named: () => [...users(), ...agents()],
    ownAgents,
  });

  const showRosterStatus = () => {
    if (!isAssignees || agentsOnly) return false;

    return team.isLoading() || team.isError();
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
            ...pickerWording(property, props.entityPicker, agentsOnly),
            specificEntityType:
              props.entityPicker?.entityTypes ?? property.specificEntityType,
            selfFilter: props.selfFilter,
            excludedIds: props.excludedIds,
            filterClosedTasks:
              property.propertyDefinitionId ===
                SYSTEM_PROPERTY_IDS.DEPENDS_ON ||
              property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.BLOCKING,
            statusCategories: props.statusCategories,
            requireTaskEdit:
              property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.BLOCKING,
            users: isAssignees ? users : undefined,
            addressLookup:
              isAssignees && !agentsOnly ? { invite: props.invite } : undefined,
            outsideTeam:
              isAssignees && !agentsOnly ? outside.isOutside : undefined,
            fillHeight: props.fillHeight,
            creation,
            agents: agentMenu.section(),
          }}
          emptyState={showRosterStatus() ? null : undefined}
          selectedOptions={() =>
            entityReferencesToIdSet(props.draft.selectedRefs())
          }
          setSelectedOptions={(picked, entityInfo) => {
            const before = entityReferencesToIdSet(props.draft.selectedRefs());
            // Picking an agent replaces the one there; the people stay.
            const newOptions = withAgents
              ? withOneAgentPicked(before, picked)
              : picked;
            if (isAssignees) {
              outside.remember(
                [...newOptions].filter(
                  (id) => !before.has(id) && !isAgentAssigneeId(id)
                )
              );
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
          onHighlightedEntity={props.onHighlightedEntity}
        />
      </Suspense>
      <Show when={isAssignees && !agentsOnly && team.isLoading()}>
        <PickerRowsSkeleton
          label={t('viewMenus.loadingTeamMembers')}
          leading="avatar"
          count={3}
        />
      </Show>
      <Show when={isAssignees && !agentsOnly && team.isError()}>
        <div role="status" class="shrink-0 px-3 py-2 text-sm text-ink-muted">
          {t('viewMenus.teamMembersUnavailable')}
        </div>
      </Show>
    </>
  );
}

/** What an entity picker's search and empty list say. */
function pickerWording(
  property: EntityProperty,
  entityPicker: EntityPickerOptions | undefined,
  agentsOnly: boolean
) {
  if (agentsOnly) {
    return {
      placeholder: t('agentAssignee.searchAgents'),
      emptyMessage: t('agentAssignee.noAgents'),
    };
  }
  return {
    placeholder:
      entityPicker?.placeholder ??
      `${property.isMultiSelect ? 'Add' : 'Change'} ${property.displayName.toLowerCase()}...`,
    emptyMessage: entityPicker?.emptyMessage,
  };
}

/**
 * The Agents part of an Assignees menu: what each agent's row says, the
 * Create an agent row, where the menu starts, and, on a project, the
 * question asked before a new agent joins it.
 */
function createAgentMenu(options: {
  enabled: boolean;
  agentsOnly: boolean;
  host: ReturnType<typeof agentAssigneeHost>;
  selfFilter: EntityEditorProps['selfFilter'];
  dialogOwner: Owner | null;
  draft: EntityEditorDraft;
  /** People and agents the menu can name. */
  named: () => readonly { id: string; name: string }[];
  /** The viewer's own and team agents, undefined until read. */
  ownAgents: () => readonly unknown[] | undefined;
}) {
  const ctx = useProperty();
  const layout = useSplitLayout();
  const agentName = (id: string) =>
    options.named().find((user) => user.id === id)?.name || 'Agent';
  const projectId = options.selfFilter?.blockId;
  // A project asks before a new agent joins it while tasks are already in
  // it; a task never asks.
  if (options.enabled && options.host === 'INITIATIVE' && projectId) {
    options.draft.guardSave(
      useProjectAgentGuard({
        projectId,
        agentName,
        owner: options.dialogOwner,
      })
    );
  }
  const section = (): AgentSectionConfig | undefined => {
    if (!options.enabled) return undefined;
    return {
      hint: (id) => {
        const hint = agentRowHint(
          id,
          entityReferencesToIdSet(options.draft.selectedRefs()),
          agentName
        );
        if (!hint) return undefined;
        return hint.kind === 'works'
          ? t('agentAssignee.worksAutomatically')
          : t('agentAssignee.replaces', { name: hint.names.join(', ') });
      },
      // Built-in agents are everyone's; setting one up is for a person with
      // none of their own or their team's.
      create: () =>
        options.ownAgents()?.length === 0
          ? {
              label: t('agentAssignee.createAgent'),
              open: () =>
                openAgentsPage(layout, 'agents', { createAgentKind: 'agent' }),
            }
          : undefined,
      startAtAgents: ctx.editorSection() === 'agents' || options.agentsOnly,
      only: options.agentsOnly,
    };
  };
  return { section };
}

function EntityEditorBody(props: EntityEditorBodyProps) {
  const draft = createEntityEditorDraft();
  const isDependency =
    draft.property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.DEPENDS_ON ||
    draft.property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.BLOCKING;
  const [menu, setMenu] = createSignal<HTMLElement>();
  const [previewContent, setPreviewContent] = createSignal<HTMLElement>();
  const [preview, setPreview] = createSignal<CombinedEntity>();
  let intentTimer: ReturnType<typeof setTimeout> | undefined;
  let closeTimer: ReturnType<typeof setTimeout> | undefined;
  const cancelClose = () => clearTimeout(closeTimer);
  const scheduleClose = () => {
    cancelClose();
    if (preview()) closeTimer = setTimeout(() => setPreview(undefined), 150);
  };
  const onHighlightedEntity = (entity: CombinedEntity | undefined) => {
    clearTimeout(intentTimer);
    if (
      !entity ||
      entity.kind !== 'entity' ||
      getEntityType(entity) !== 'TASK'
    ) {
      scheduleClose();
      return;
    }
    cancelClose();
    if (preview()?.id === entity.id) return;
    intentTimer = setTimeout(() => setPreview(entity), 150);
  };
  onCleanup(() => {
    clearTimeout(intentTimer);
    cancelClose();
  });

  const selector = (
    <EntityEditorSelector
      selfFilter={props.selfFilter}
      entityPicker={props.entityPicker}
      excludedIds={props.excludedIds}
      statusCategories={props.statusCategories}
      dialogOwner={props.dialogOwner}
      invite={props.invite}
      draft={draft}
      onHighlightedEntity={isDependency ? onHighlightedEntity : undefined}
    />
  );
  const popoverClass = () => {
    if (isDependency) {
      return 'w-80 max-w-[min(320px,var(--kb-popper-content-available-width),calc(100vw-1rem))]';
    }
    // Room for the Agents section's note and rows below the people.
    if (listsAgents(draft.property, props.selfFilter)) {
      return 'max-w-80 max-h-[30rem]';
    }
  };
  return (
    <EditorPopover
      onClose={draft.closeAndSave}
      contentRef={isDependency ? setMenu : undefined}
      additionalContentRef={isDependency ? previewContent : undefined}
      class={popoverClass()}
    >
      <Show when={isDependency} fallback={selector}>
        <HoverCard
          trigger={selector}
          triggerAs="div"
          triggerClass="flex min-h-0 flex-1 flex-col"
          anchorRef={menu()}
          contentRef={setPreviewContent}
          placement="right-start"
          flip
          fitViewport
          closeOnScroll={false}
          open={!!preview()}
          onOpenChange={(open) => {
            if (!open) setPreview(undefined);
          }}
          content={
            <Show when={preview()}>
              {(entity) => (
                <PopupPreview
                  mouseEnter={cancelClose}
                  mouseLeave={scheduleClose}
                  class="max-w-[min(var(--kb-popper-content-available-width),calc(100vw-1rem))] max-h-[min(36rem,var(--kb-popper-content-available-height),calc(100dvh-1rem))] overflow-y-auto"
                  documentInfo={{
                    id: entity().id,
                    name: getEntityName(entity()),
                    type: 'task',
                    params: {},
                    isOpenable: true,
                  }}
                />
              )}
            </Show>
          }
        />
      </Show>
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
  return (
    <>
      <Show when={isEntityProperty(ctx.property())}>
        <PickerSheet.Root open={ctx.editorOpen()} onCancel={ctx.closeEditor}>
          <EntitySheetBody
            selfFilter={props.selfFilter}
            entityPicker={props.entityPicker}
            excludedIds={props.excludedIds}
            statusCategories={props.statusCategories}
            dialogOwner={owner}
            invite={taskInvite.invite()}
          />
        </PickerSheet.Root>
      </Show>
      <taskInvite.Launcher />
    </>
  );
}

function EntitySheetBody(props: EntityEditorBodyProps) {
  const ctx = useProperty();
  const draft = createEntityEditorDraft();
  return (
    <>
      <PickerSheet.Header
        title={
          ctx.editorSection() === 'agents-only' &&
          listsAgents(draft.property, props.selfFilter)
            ? t('agentAssignee.assignToAgent')
            : draft.property.displayName
        }
        onDone={() => fireAndForget(draft.closeAndSave(), 'property-editor')}
      />
      <PickerSheet.Body>
        <EntityEditorSelector
          selfFilter={props.selfFilter}
          entityPicker={props.entityPicker}
          excludedIds={props.excludedIds}
          statusCategories={props.statusCategories}
          dialogOwner={props.dialogOwner}
          invite={props.invite}
          draft={draft}
          fillHeight
          onCancel={ctx.closeEditor}
        />
      </PickerSheet.Body>
    </>
  );
}
