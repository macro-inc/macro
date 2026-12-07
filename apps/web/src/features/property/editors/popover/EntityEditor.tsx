import { useProjectPropertyCreation } from '@app/features/projects/project-property-creation';
import { t } from '@app/lib/i18n';
import { PickerSheet } from '@components/app/mobile/PickerSheet';
import { PopupPreview } from '@core/component/DocumentPreview';
import {
  HoverCard,
  useHoldParentHoverCardOpen,
} from '@core/component/HoverCard';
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
import type { TaskStatusCategories } from '@property/utils/task-status';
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
import { useProperty } from '../../core/context';
import { useAgentAssignees } from '../../queries/agent-assignees';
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
import type { CreatedEntity, EntityPickerOptions } from '../selectors/types';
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
    setDirty(false);
    ctx.closeEditor();
    if (!changed) return;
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
  };
}

type EntityEditorDraft = ReturnType<typeof createEntityEditorDraft>;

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
  const agents = useAgentAssignees(() => isAssignees);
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
  const showRosterStatus = () => {
    if (!isAssignees) return false;

    return team.isLoading() || team.isError();
  };

  // A task's Project picker can create the project it needs. One the
  // composer creates arrives after the picker closed, so it saves directly.
  const ctx = useProperty();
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
              `${property.isMultiSelect ? 'Add' : 'Change'} ${property.displayName.toLowerCase()}...`,
            emptyMessage: props.entityPicker?.emptyMessage,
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
          onHighlightedEntity={props.onHighlightedEntity}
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
          props.selfFilter?.entityType === 'INITIATIVE' &&
          property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.ASSIGNEES
        }
      >
        <p class="border-t border-edge-muted px-3 py-2 text-xs text-ink-muted">
          Agents assigned to this project automatically take on tasks created in
          or moved into it. A private agent only works on tasks its owner adds;
          assign a team agent to also cover tasks your teammates add.
        </p>
      </Show>
    </>
  );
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
  return (
    <EditorPopover
      onClose={draft.closeAndSave}
      contentRef={isDependency ? setMenu : undefined}
      additionalContentRef={isDependency ? previewContent : undefined}
      class={
        isDependency
          ? 'w-80 max-w-[min(320px,var(--kb-popper-content-available-width),calc(100vw-1rem))]'
          : undefined
      }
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
        title={draft.property.displayName}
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
