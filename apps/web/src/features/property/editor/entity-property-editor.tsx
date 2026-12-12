import { t } from '@app/lib/i18n';
import { EntityIcon } from '@core/component/EntityIcon';
import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import type { ListNavActions } from '@core/util/useListKeyBindings';
import CircleDashedEmpty from '@icon/system/regular/circle-dashed.svg';
import { copyEntityReferences } from '@property/utils/copy-entity-references';
import { usePinnedContactUsers } from '@queries/contacts/use-directory';
import type { OutsideTeamEntity } from '@queries/share/outside-team-people';
import { useTeamMembers } from '@queries/team/members';
import type { EntityReference } from '@service-properties/generated/schemas/entityReference';
import {
  CommandMenuEmptyState,
  CommandMenuList,
  createCommandListController,
} from '@ui';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  createUniqueId,
  getOwner,
  Match,
  type Setter,
  Show,
  Switch,
  untrack,
} from 'solid-js';
import { match } from 'ts-pattern';
import { isAgentAssigneeId } from '../agent-assignee/agent-assignee';
import { useProjectAgentGuard } from '../agent-assignee/project-agent-guard';
import { SYSTEM_PROPERTY_IDS } from '../constants';
import { useMaybePropertiesContext } from '../context/PropertiesContext';
import { PickerRowsSkeleton } from '../editors/picker-skeleton';
import {
  assigneeOptions,
  assigneeSections,
  pickedOutsiders,
  sameOptions,
} from '../editors/selectors/assignee-options';
import {
  type CombinedEntity,
  getEntityName,
  getEntityType,
} from '../editors/selectors/entityUtils';
import { OptionCheckBox } from '../editors/selectors/OptionCheckBox';
import { useOutsideAssignees } from '../editors/selectors/outside-assignees';
import { usePropertyEntityDisplay } from '../hooks/usePropertyEntityDisplay';
import { useAssignableAgents } from '../queries/agent-assignees';
import type {
  Property,
  PropertyApiValues,
  PropertyDefinitionDomain,
} from '../types';
import { propertyNameInSentence } from '../utils/system-labels';
import { createGuardedHighlight } from './guarded-highlight';
import { useEntitiesForProperty } from './hooks/useEntitiesForProperty';
import { type SavedValueState, SavedValueStatus } from './saved-value-status';

type EntityPropertyRow =
  | { type: 'clear'; separatorBefore: boolean }
  | {
      type: 'entity';
      entity: CombinedEntity;
      separatorBefore: boolean;
      /** A section's heading above the row. */
      heading?: string;
    };

/** Saves once the person confirms; a declined pick saves nothing. */
async function saveOnceConfirmed(answer: Promise<boolean>, save: () => void) {
  if (await answer) save();
}

const SEARCH_FOR_ENTITY: Record<string, () => string> = {
  USER: () => t('taskProperties.searchForUser'),
  DOCUMENT: () => t('taskProperties.searchForDocument'),
  CHANNEL: () => t('taskProperties.searchForChannel'),
  PROJECT: () => t('taskProperties.searchForFolder'),
  CHAT: () => t('taskProperties.searchForChat'),
  COMPANY: () => t('taskProperties.searchForCompany'),
  CONTACT: () => t('taskProperties.searchForContact'),
  THREAD: () => t('taskProperties.searchForThread'),
  TASK: () => t('taskProperties.searchForTask'),
  INITIATIVE: () => t('taskProperties.searchForInitiative'),
  DATABASE_ROW: () => t('taskProperties.searchForDatabaseRow'),
  CALENDAR_EVENT: () => t('taskProperties.searchForCalendarEvent'),
  CALL_RECORD: () => t('taskProperties.searchForCallRecord'),
};

function searchForEntityPlaceholder(
  property: { specificEntityType?: string | null } | undefined
): string {
  const type = property?.specificEntityType;
  return (
    (type ? SEARCH_FOR_ENTITY[type]?.() : undefined) ??
    t('taskProperties.searchForEntity')
  );
}

function selectedEntityRefs(
  property: Property | PropertyDefinitionDomain
): EntityReference[] {
  if (!('value' in property) || property.valueType !== 'ENTITY') return [];
  return copyEntityReferences(property.value ?? []);
}

export function EntityPropertyEditor(props: {
  property?: Property | PropertyDefinitionDomain;
  /** The one task or project being edited, whose outside people are offered. */
  outsideTeamEntity?: OutsideTeamEntity;
  searchValue: Accessor<string>;
  selectedIndex: Accessor<number>;
  setSelectedIndex: Setter<number>;
  onSubmit: (value: EntityReference) => void;
  onSave: (
    apiValues: PropertyApiValues,
    event?: KeyboardEvent | MouseEvent
  ) => void;
  setKeybindings: (binding: ListNavActions) => void;
  setPlaceholder: Setter<string>;
  selectedEntityCount: number;
  savedValueState: SavedValueState;
}) {
  const propertiesContext = useMaybePropertiesContext();
  const definitionId = () => {
    const property = props.property;
    if (!property) return '';
    if ('propertyDefinitionId' in property) {
      return property.propertyDefinitionId;
    }

    return property.id;
  };
  const isAssignees = () => definitionId() === SYSTEM_PROPERTY_IDS.ASSIGNEES;
  const agents = useAssignableAgents(isAssignees).agents;
  const team = useTeamMembers(isAssignees);
  const [localSelectedRefs, setLocalSelectedRefs] = createSignal(
    props.property ? selectedEntityRefs(props.property) : []
  );
  const [orderedSelectedIds, setOrderedSelectedIds] = createSignal(
    localSelectedRefs().map((ref) => ref.entity_id)
  );
  let syncedPropertyId = definitionId();
  let syncedSelectionKey = props.property
    ? selectedEntityRefs(props.property)
        .map((ref) => ref.entity_id)
        .sort()
        .join('\0')
    : '';
  const [openOrderFrozen, setOpenOrderFrozen] = createSignal(false);

  createEffect(() => {
    const propertyId = definitionId();
    const refs = props.property ? selectedEntityRefs(props.property) : [];
    const nextSelectionKey = refs
      .map((ref) => ref.entity_id)
      .sort()
      .join('\0');

    if (propertyId !== syncedPropertyId) {
      syncedPropertyId = propertyId;
      syncedSelectionKey = nextSelectionKey;
      setOpenOrderFrozen(false);
      setLocalSelectedRefs(refs);
      setOrderedSelectedIds(refs.map((ref) => ref.entity_id));
      return;
    }

    if (openOrderFrozen() || nextSelectionKey === syncedSelectionKey) return;

    syncedSelectionKey = nextSelectionKey;
    setLocalSelectedRefs(refs);
    setOrderedSelectedIds(refs.map((ref) => ref.entity_id));
  });

  createEffect(() => {
    props.setPlaceholder(searchForEntityPlaceholder(props.property));
  });

  createEffect(() => {
    props.searchValue();
    props.setSelectedIndex(0);
  });

  const selectEntity = (entity: CombinedEntity) => {
    const entityType = getEntityType(entity);
    if (!entityType) return;
    if (isAssignees()) outside.remember([entity.id]);
    const entityRef: EntityReference = {
      entity_id: entity.id,
      entity_type: entityType,
    };
    const ask = projectAgentGuard();
    if (!ask) {
      props.onSubmit(entityRef);
      return;
    }
    const before = localSelectedRefs();
    fireAndForget(
      saveOnceConfirmed(ask(before, [...before, entityRef]), () =>
        props.onSubmit(entityRef)
      ),
      'property-editor'
    );
  };

  const canGroupMultiValues = () => {
    if (!props.property?.isMultiSelect) return false;
    if (props.selectedEntityCount !== 1) return false;

    return 'value' in props.property;
  };

  // Adding to references that haven't been read would save only the new one
  // and drop the rest; a single reference is replaced either way.
  const waitsForSavedValue = () =>
    Boolean(props.property?.isMultiSelect) && props.savedValueState !== 'known';

  const localSelectedIds = createMemo(() =>
    localSelectedRefs().map((ref) => ref.entity_id)
  );
  createEffect(() => {
    if (!isAssignees()) return;
    propertiesContext?.retainAssignees(localSelectedIds());
  });
  const people = usePinnedContactUsers(
    propertiesContext?.retainedAssigneeIds ?? (() => []),
    isAssignees
  );
  const outside = useOutsideAssignees({
    enabled: isAssignees,
    entity: () => props.outsideTeamEntity,
    team,
  });
  const viewerId = useUserId();
  const [pickedPeople, setPickedPeople] = createSignal<
    readonly { id: string; name: string }[]
  >([]);
  const users = createMemo(
    () => {
      if (!isAssignees()) return undefined;
      const picked = pickedOutsiders(pickedPeople(), {
        team: team.users(),
        viewerId: viewerId(),
      });
      return assigneeOptions({
        team: team.users(),
        agents: agents(),
        outsideIds: [...outside.ids(), ...picked.map((user) => user.id)],
        named: [...people(), ...outside.named(), ...picked],
        retainedIds: propertiesContext?.retainedAssigneeIds() ?? [],
        viewerId: viewerId(),
      });
    },
    undefined,
    // A pick that lists nobody new keeps the rows in place.
    { equals: sameOptions }
  );
  const { entities, typedAddress } = useEntitiesForProperty(
    () => props.property,
    props.searchValue,
    {
      users,
      addressLookup: isAssignees,
      outsideTeam: () => (isAssignees() ? outside.isOutside : undefined),
      selectedUserIds: localSelectedIds,
      selectedIds: () => {
        if (!isAssignees()) return undefined;

        return localSelectedIds();
      },
    }
  );

  const orderedEntities = createMemo(() => {
    if (!canGroupMultiValues()) return entities();

    const selectedAtOpen = orderedSelectedIds();
    const selected = entities().filter((entity) =>
      selectedAtOpen.includes(entity.id)
    );
    const remaining = entities().filter(
      (entity) => !selectedAtOpen.includes(entity.id)
    );

    return [...selected, ...remaining];
  });

  // What an empty list says about a whole typed address nobody listed.
  const addressStatus = () => {
    const typed = typedAddress();
    if (!typed) return undefined;
    return match(typed)
      .with({ t: 'pending' }, () => t('common.loadingOptions'))
      .with({ t: 'no-account' }, ({ address }) =>
        t('viewMenus.addressWithoutAccountDescription', { email: address })
      )
      .with({ t: 'failed' }, ({ address }) =>
        t('viewMenus.addressLookupFailed', { email: address })
      )
      .with({ t: 'account' }, () => undefined)
      .exhaustive();
  };

  const searchQuery = () => props.searchValue().trim();
  const showClearAllRow = () =>
    canGroupMultiValues() && orderedSelectedIds().length > 0;
  const showClearAllAtTop = () => showClearAllRow() && !searchQuery();
  const showClearAllAtBottom = () => showClearAllRow() && !!searchQuery();

  const rows = createMemo(() => {
    const nextRows: EntityPropertyRow[] = [];
    if (waitsForSavedValue()) return nextRows;

    if (showClearAllAtTop()) {
      nextRows.push({ type: 'clear', separatorBefore: false });
    }

    const selectedAtOpen = canGroupMultiValues() ? orderedSelectedIds() : [];
    const pinned = orderedEntities().findIndex(
      (entity) => !selectedAtOpen.includes(entity.id)
    );
    const sections =
      isAssignees() && !searchQuery()
        ? assigneeSections(
            orderedEntities().map((entity) => entity.id),
            pinned === -1 ? orderedEntities().length : pinned,
            outside.isOutside
          )
        : { outside: -1, agents: -1 };
    for (const [index, entity] of orderedEntities().entries()) {
      let separatorBefore = sections.agents === index;
      if (canGroupMultiValues() && index > 0) {
        const previous = orderedEntities()[index - 1];
        separatorBefore ||=
          selectedAtOpen.includes(previous.id) &&
          !selectedAtOpen.includes(entity.id);
      }

      nextRows.push({
        type: 'entity',
        entity,
        separatorBefore,
        heading:
          sections.outside === index
            ? t('viewMenus.outsideYourTeam')
            : undefined,
      });
    }

    if (showClearAllAtBottom()) {
      nextRows.push({
        type: 'clear',
        separatorBefore: orderedEntities().length > 0,
      });
    }

    return nextRows;
  });

  const toggleEntity = (
    entity: CombinedEntity,
    event?: KeyboardEvent | MouseEvent
  ) => {
    if (!canGroupMultiValues()) {
      selectEntity(entity);
      return;
    }

    const entityType = getEntityType(entity);
    if (!entityType) return;
    const selectedIds = localSelectedIds();
    setOpenOrderFrozen(true);
    // Picking an agent for Assignees replaces the agent there.
    const replacesAgent = isAssignees() && isAgentAssigneeId(entity.id);
    const savedRefs = localSelectedRefs();
    const nextRefs = savedRefs.filter(
      (ref) =>
        ref.entity_id !== entity.id &&
        !(replacesAgent && isAgentAssigneeId(ref.entity_id))
    );
    if (!selectedIds.includes(entity.id)) {
      nextRefs.push({ entity_id: entity.id, entity_type: entityType });
      if (isAssignees()) {
        outside.remember([entity.id]);
        if (entity.kind === 'user') {
          setPickedPeople((previous) => [
            ...previous.filter(({ id }) => id !== entity.id),
            { id: entity.id, name: entity.data.name },
          ]);
        }
      }
    }

    const save = () => {
      setLocalSelectedRefs(nextRefs);
      props.onSave(
        {
          valueType: 'ENTITY',
          refs: nextRefs.length > 0 ? nextRefs : null,
        },
        event
      );
    };
    const ask = projectAgentGuard();
    if (!ask) {
      save();
      return;
    }
    fireAndForget(
      saveOnceConfirmed(ask(savedRefs, nextRefs), save),
      'property-editor'
    );
  };

  // A project asks before a new agent joins it while tasks are already in
  // it, as its Assignees menu does.
  const editorOwner = getOwner();
  const guardedProjectId = createMemo(() => {
    const entity = props.outsideTeamEntity;
    return isAssignees() && entity?.entityType === 'initiative'
      ? entity.id
      : undefined;
  });
  const projectAgentGuard = createMemo(() => {
    const projectId = guardedProjectId();
    if (!projectId) return undefined;
    return untrack(() =>
      useProjectAgentGuard({
        projectId,
        agentName: (id) =>
          users()?.find((user) => user.id === id)?.name ||
          t('taskProperties.agent'),
        owner: editorOwner,
      })
    );
  });

  const clearAllEntities = (event?: KeyboardEvent | MouseEvent) => {
    if (!showClearAllRow()) return;

    setOpenOrderFrozen(true);
    setLocalSelectedRefs([]);
    props.onSave({ valueType: 'ENTITY', refs: null }, event);
  };

  const selectRow = (
    row: EntityPropertyRow,
    event?: KeyboardEvent | MouseEvent
  ) => {
    if (row.type === 'clear') {
      clearAllEntities(event);
      return;
    }

    toggleEntity(row.entity, event);
  };

  const listController = createCommandListController({
    items: rows,
    selectedIndex: props.selectedIndex,
    setSelectedIndex: props.setSelectedIndex,
  });
  const highlight = createGuardedHighlight({
    rows,
    guarded: () => rows()[0]?.type === 'clear',
    searchValue: props.searchValue,
    selectedIndex: props.selectedIndex,
    listController,
  });

  props.setKeybindings({
    select: (event) => {
      const row = rows()[highlight.highlightedIndex()];
      if (row) selectRow(row, event);
    },
    next: highlight.selectNext,
    previous: highlight.selectPrevious,
  });

  const listId = createUniqueId();
  return (
    <div>
      <Show
        when={rows().length > 0}
        fallback={
          <Show
            when={waitsForSavedValue()}
            fallback={
              <Show
                when={!(isAssignees() && team.isLoading())}
                fallback={
                  <PickerRowsSkeleton
                    label={t('viewMenus.loadingTeamMembers')}
                    leading="avatar"
                  />
                }
              >
                <CommandMenuEmptyState>
                  <Switch
                    fallback={
                      props.searchValue().trim()
                        ? t('taskProperties.noMatchingEntities')
                        : t('taskProperties.noEntitiesAvailable')
                    }
                  >
                    <Match when={isAssignees() && team.isError()}>
                      {t('viewMenus.teamMembersUnavailable')}
                    </Match>
                    <Match when={addressStatus()}>{addressStatus()}</Match>
                  </Switch>
                </CommandMenuEmptyState>
              </Show>
            }
          >
            <SavedValueStatus
              state={props.savedValueState}
              valuesLabel={
                props.property
                  ? propertyNameInSentence(props.property)
                  : t('taskProperties.values')
              }
            />
          </Show>
        }
      >
        <Show when={isAssignees() && team.isLoading()}>
          <PickerRowsSkeleton
            label={t('viewMenus.loadingTeamMembers')}
            leading="avatar"
            count={2}
          />
        </Show>
        <Show when={isAssignees() && team.isError()}>
          <div role="status" class="px-3 py-2 text-sm text-ink-muted">
            {t('viewMenus.teamMembersUnavailable')}
          </div>
        </Show>
        {/* Only Clear all is left, so the typed address needs its answer. */}
        <Show when={orderedEntities().length === 0 && addressStatus()}>
          {(status) => (
            <div role="status" class="px-3 py-2 text-sm text-ink-muted">
              {status()}
            </div>
          )}
        </Show>
        <CommandMenuList
          items={rows()}
          selectedIndex={highlight.highlightedIndex()}
          scrollSelectedIntoView={listController.shouldScrollSelectedIntoView()}
          itemId={(_, index) => `${listId}-entity-option-${index}`}
          beforeItem={(row) => (
            <>
              <Show when={row.separatorBefore}>
                <div class="mx-2 my-1 h-px bg-edge-muted/50" />
              </Show>
              <Show when={row.type === 'entity' && row.heading}>
                {(heading) => (
                  <div class="px-2 pt-2 pb-1 text-xs font-medium text-ink-muted">
                    {heading()}
                  </div>
                )}
              </Show>
            </>
          )}
          onSelect={(row, _, event) => selectRow(row, event)}
          onItemMouseMove={highlight.selectFromPointer}
        >
          {(row) => (
            <Switch>
              <Match when={row.type === 'clear'}>
                <CircleDashedEmpty class="size-4 text-ink-muted opacity-50" />
                <span class="min-w-0 flex-1 truncate text-ink-muted">
                  {t('taskProperties.clearAll', {
                    property: props.property
                      ? propertyNameInSentence(props.property)
                      : t('taskProperties.entities'),
                  })}
                </span>
              </Match>
              <Match when={row.type === 'entity' && row.entity}>
                {(entity) => (
                  <EntityRowContent
                    entity={entity()}
                    multiselect={canGroupMultiValues()}
                    selected={localSelectedIds().includes(entity().id)}
                  />
                )}
              </Match>
            </Switch>
          )}
        </CommandMenuList>
      </Show>
    </div>
  );
}

function EntityRowContent(props: {
  entity: CombinedEntity;
  multiselect?: boolean;
  selected?: boolean;
}) {
  const { icon } = usePropertyEntityDisplay(
    () => props.entity.id,
    () =>
      props.entity.kind === 'database_row'
        ? undefined
        : getEntityType(props.entity)
  );

  return (
    <>
      <Show when={props.multiselect}>
        <OptionCheckBox checked={Boolean(props.selected)} multiselect />
      </Show>
      <span class="size-4 flex items-center justify-center shrink-0">
        <Show when={props.entity.kind === 'database_row'} fallback={icon()}>
          <EntityIcon
            targetType="database"
            appearance={
              props.entity.kind === 'database_row'
                ? props.entity.data.databaseAppearance
                : undefined
            }
            size="xs"
          />
        </Show>
      </span>
      <div class="flex-1 min-w-0 text-left">
        <p class="truncate text-sm font-medium">
          {getEntityName(props.entity)}
          <Show
            when={
              props.entity.kind === 'database_row' &&
              (props.entity.data.databaseName || props.entity.data.tableName)
            }
          >
            {' '}
            <span class="font-normal opacity-50">
              {props.entity.kind === 'database_row'
                ? [props.entity.data.databaseName, props.entity.data.tableName]
                    .filter(Boolean)
                    .join(' · ')
                : ''}
            </span>
          </Show>
        </p>
      </div>
    </>
  );
}
