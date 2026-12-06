import { openAgentsPage } from '@app/features/agents-view/primitives/open-page';
import { useProjectPropertyCreation } from '@app/features/projects/project-property-creation';
import { t } from '@app/lib/i18n';
import { PickerSheet } from '@components/app/mobile/PickerSheet';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useHoldParentHoverCardOpen } from '@core/component/HoverCard';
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
  createEffect,
  createMemo,
  createSignal,
  getOwner,
  type Owner,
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
import { useQuickAccessEntities } from '../selectors/entityUtils';
import {
  outsideTeamEntity,
  useOutsideAssignees,
} from '../selectors/outside-assignees';
import { PropertyEntitySelector } from '../selectors/PropertyEntitySelector';
import type {
  AgentSectionConfig,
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
  let closing = false;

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
    if (closing) return;
    if (dirty() && !refsEqual(selectedRefs(), initialRefs)) {
      const refs = selectedRefs();
      const apiValues: PropertyApiValues = {
        valueType: 'ENTITY',
        refs: refs.length > 0 ? refs : null,
      };
      const ask = guard;
      if (ask) {
        // The guard reads what it needs while the editor is open; the editor
        // then closes before any question, which it would sit under, and a
        // later dismissal of the closed editor saves nothing again.
        closing = true;
        const answer = ask(initialRefs, refs);
        ctx.closeEditor();
        if (!(await answer)) return;
      }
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
  return (
    <EditorPopover
      onClose={draft.closeAndSave}
      // Room for the Agents section's note and rows below the people.
      class={
        listsAgents(draft.property, props.selfFilter)
          ? 'max-w-80 max-h-[30rem]'
          : undefined
      }
    >
      <EntityEditorSelector
        selfFilter={props.selfFilter}
        entityPicker={props.entityPicker}
        dialogOwner={props.dialogOwner}
        invite={props.invite}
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
  return (
    <>
      <Show when={isEntityProperty(ctx.property())}>
        <PickerSheet.Root open={ctx.editorOpen()} onCancel={ctx.closeEditor}>
          <EntitySheetBody
            selfFilter={props.selfFilter}
            entityPicker={props.entityPicker}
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
