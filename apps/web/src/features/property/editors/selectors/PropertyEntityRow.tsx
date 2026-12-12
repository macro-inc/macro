import { t } from '@app/lib/i18n';
import { EntityIcon } from '@core/component/EntityIcon';
import { UserIcon } from '@core/component/UserIcon';
import { isBotPrincipalId } from '@core/constant/macroAgent';
import {
  emailToId,
  getShownEmailFor,
  hasNoAccount,
  tryMacroId,
} from '@core/user';
import { Entity, type EntityData } from '@entity';
import CheckIcon from '@icon/system/regular/check.svg';
import LockIcon from '@icon/system/regular/lock.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import {
  isAccessiblePreviewItem,
  isPreviewItemNoAccess,
  useItemIdentityQuery,
} from '@queries/preview';
import { cn, InlineCheckbox } from '@ui';
import { createEffect, createMemo, For, type JSX, Show } from 'solid-js';
import { AgentPortrait } from '../../agent-assignee/AgentPortrait';
import { isAgentAssigneeId } from '../../agent-assignee/agent-assignee';
import type { CombinedEntity } from './entityUtils';
import { OptionCheckBox } from './OptionCheckBox';

type UserEntityParts = {
  name: string;
  email?: string;
};

function getUserEntityParts(entity: CombinedEntity): UserEntityParts | null {
  if (entity.kind !== 'user') return null;

  const name = entity.data.name;
  const email = getShownEmailFor(entity.data.id, entity.data.email);
  if (!name || name === email) return { name: name || email || '' };
  return { name, email };
}

/** Gets display name for a CombinedEntity */
export function getEntityName(entity: CombinedEntity): string {
  if (entity.kind === 'user') {
    return (
      entity.data.name ||
      getShownEmailFor(entity.data.id, entity.data.email) ||
      ''
    );
  }
  if (entity.kind === 'database_row') {
    return entity.data.title || t('viewMenus.untitledRow');
  }

  const data = entity.data;
  if (data.type === 'email') {
    return data.name ?? t('taskProperties.noSubject');
  }
  return data.name ?? '';
}

/**
 * An option's `aria-selected`: in a multi-select list what is picked, in a
 * single-select one the highlighted row, which Enter takes.
 */
export function optionSelected(option: {
  optionId?: string;
  multiselect: boolean;
  picked: boolean;
  highlighted: boolean;
}) {
  if (!option.optionId) return undefined;
  return option.multiselect ? option.picked : option.highlighted;
}

/** One item the entity selector lists. */
export function PropertyEntityRow(props: {
  entity: CombinedEntity;
  index: number;
  selected: boolean;
  highlighted: boolean;
  /** The highlight moves by keys. */
  keyboardMode: boolean;
  /** A line above the row, where the selected items or a section end. */
  divider: boolean;
  /** A section's heading above the row. */
  heading?: string;
  /**
   * The row is in an Agents section: it says `hint` beside the agent's name
   * in place of the word "Agent".
   */
  agentRow?: { hint?: string };
  multiselect: boolean;
  visibleCheckboxes?: boolean;
  inSheet: boolean;
  /** The row's id as an option of the picker's listbox. */
  optionId?: string;
  /** A status mark after the name. */
  accessory?: JSX.Element;
  dependencyTask?: boolean;
  onToggle: () => void;
  onMouseEnter: () => void;
}) {
  let row!: HTMLDivElement;
  const taskIdentity = createMemo(() =>
    props.dependencyTask
      ? useItemIdentityQuery(() => ({ type: 'document', id: props.entity.id }))
      : undefined
  );
  const taskUnavailable = () => {
    const current = taskIdentity()?.data();
    return current !== undefined && isPreviewItemNoAccess(current);
  };
  const taskName = () => {
    const current = taskIdentity()?.data();
    if (current && isAccessiblePreviewItem(current)) {
      return current.name || t('entityActions.taskUntitled');
    }
    return getEntityName(props.entity) || t('entityActions.taskUntitled');
  };
  // The virtualizer scrolls its own list, not a scroller around it.
  createEffect(() => {
    if (props.highlighted && props.keyboardMode)
      row.scrollIntoView({ block: 'nearest' });
  });

  return (
    <>
      <Show when={props.divider}>
        <div class="my-1 border-t border-edge-divider" />
      </Show>
      <Show when={props.heading}>
        {(heading) => (
          <div class="px-2 pt-2 pb-1 text-xs font-medium text-ink-muted">
            {heading()}
          </div>
        )}
      </Show>
      <div
        ref={row}
        data-entity-index={props.index}
        id={props.optionId}
        role={props.inSheet ? 'checkbox' : 'option'}
        aria-checked={props.inSheet ? props.selected : undefined}
        aria-selected={optionSelected({
          optionId: props.optionId,
          multiselect: props.multiselect,
          picked: props.selected,
          highlighted: props.highlighted,
        })}
        tabIndex={props.inSheet ? 0 : undefined}
        // The virtualizer takes pointer events off its rows while it scrolls.
        class="pointer-events-auto group rounded-lg w-full flex items-center justify-between gap-1.5 p-1.5 px-2 text-left text-ink font-normal cursor-default min-w-0 touch:min-h-12"
        classList={{
          'bg-hover': props.highlighted,
        }}
        onClick={() => props.onToggle()}
        onKeyDown={(event) => {
          if (event.key === 'Enter' || (props.inSheet && event.key === ' ')) {
            event.preventDefault();
            props.onToggle();
          }
        }}
        onMouseEnter={() => props.onMouseEnter()}
      >
        <Show when={props.multiselect}>
          <div class="shrink-0 flex">
            <Show
              when={props.inSheet}
              fallback={
                <OptionCheckBox
                  checked={props.selected}
                  multiselect
                  visible={props.visibleCheckboxes}
                />
              }
            >
              <InlineCheckbox checked={props.selected} size="md" />
            </Show>
          </div>
        </Show>
        <div class="flex items-center gap-2 flex-1 min-w-0">
          <div class="size-4 shrink-0 flex items-center">
            <Show
              when={props.entity.kind !== 'database_row'}
              fallback={
                <EntityIcon
                  targetType="database"
                  appearance={
                    props.entity.kind === 'database_row'
                      ? props.entity.data.databaseAppearance
                      : undefined
                  }
                  size="fill"
                />
              }
            >
              <Show
                when={props.entity.kind === 'entity'}
                fallback={
                  // An agent shows the avatar a person does: its photo or its
                  // initial.
                  <Show
                    when={isAgentAssigneeId(props.entity.id)}
                    fallback={
                      <UserIcon
                        id={props.entity.id}
                        name={
                          props.entity.kind === 'user'
                            ? props.entity.data.name
                            : undefined
                        }
                        size="sm"
                        isDeleted={false}
                        suppressClick={true}
                        photoUrl={
                          props.entity.kind === 'user'
                            ? props.entity.data.photoUrl
                            : undefined
                        }
                      />
                    }
                  >
                    <AgentPortrait
                      id={props.entity.id}
                      name={getEntityName(props.entity)}
                      photoUrl={
                        props.entity.kind === 'user'
                          ? props.entity.data.photoUrl
                          : undefined
                      }
                    />
                  </Show>
                }
              >
                <Show
                  when={!taskUnavailable()}
                  fallback={<LockIcon class="size-4 text-ink-muted" />}
                >
                  <Entity.Icon entity={props.entity.data as EntityData} />
                </Show>
              </Show>
            </Show>
          </div>
          <span class="truncate min-w-0 max-w-full">
            <Show
              when={props.entity.kind !== 'database_row'}
              fallback={
                <>
                  {getEntityName(props.entity)}
                  <Show
                    when={
                      props.entity.kind === 'database_row' &&
                      (props.entity.data.databaseName ||
                        props.entity.data.tableName)
                    }
                  >
                    {' '}
                    <span class="opacity-50">
                      {props.entity.kind === 'database_row'
                        ? [
                            props.entity.data.databaseName,
                            props.entity.data.tableName,
                          ]
                            .filter(Boolean)
                            .join(' · ')
                        : ''}
                    </span>
                  </Show>
                </>
              }
            >
              <Show
                when={props.entity.kind === 'entity'}
                fallback={
                  <Show
                    when={getUserEntityParts(props.entity)}
                    fallback={getEntityName(props.entity)}
                  >
                    {(parts) => (
                      <>
                        {parts().name}
                        {/* An agent's handle would crowd out what it does. */}
                        <Show when={!props.agentRow && parts().email}>
                          {/* An en space is the 0.5em gap; unlike a margin, Safari's truncated-text tooltip keeps it. */}
                          {' '}
                          <span class="opacity-50">{parts().email}</span>
                        </Show>
                      </>
                    )}
                  </Show>
                }
              >
                <Show
                  when={props.dependencyTask}
                  fallback={
                    <Entity.Title entity={props.entity.data as EntityData} />
                  }
                >
                  <Show
                    when={!taskUnavailable()}
                    fallback={t('entityActions.taskUnavailable')}
                  >
                    {taskName()}
                  </Show>
                </Show>
              </Show>
            </Show>
          </span>
          {props.accessory}
          <Show
            when={props.agentRow}
            fallback={
              <>
                <Show when={isBotPrincipalId(props.entity.id)}>
                  <span class="shrink-0 text-xs text-ink-muted">
                    {t('taskProperties.agentBadge')}
                  </span>
                </Show>
                {/* Only assigned rows: reading every listed person's account
                    would look each one up. */}
                <Show
                  when={
                    props.selected &&
                    props.entity.kind === 'user' &&
                    hasNoAccount(tryMacroId(props.entity.id))
                  }
                >
                  <span class="shrink-0 text-xs text-ink-muted">
                    {t('viewMenus.invited')}
                  </span>
                </Show>
              </>
            }
          >
            {(agentRow) => (
              <Show when={agentRow().hint}>
                {(hint) => (
                  <span class="ml-auto min-w-0 max-w-[60%] shrink truncate text-xs text-ink-muted">
                    {hint()}
                  </span>
                )}
              </Show>
            )}
          </Show>
        </div>
        <Show when={!props.multiselect && props.selected}>
          <CheckIcon class="size-3.5 shrink-0 text-accent" />
        </Show>
      </div>
    </>
  );
}
/** The row after the listed people for a typed address. */
export type AddressRow = {
  email: string;
  label: string;
  /** A multiselect picker checks it, as it would a listed person. */
  checkbox: boolean;
  choose: () => void;
};

/** A typed address's row: a calendar guest to add, or someone to invite. */
export function PropertyAddressRow(props: {
  row: AddressRow;
  multiselect: boolean;
  visibleCheckboxes?: boolean;
  highlighted: boolean;
  optionId?: string;
  onMouseEnter: () => void;
}) {
  return (
    <div
      id={props.optionId}
      role={props.optionId ? 'option' : undefined}
      aria-selected={optionSelected({
        optionId: props.optionId,
        multiselect: props.multiselect,
        picked: false,
        highlighted: props.highlighted,
      })}
      class="group rounded-lg w-full flex items-center justify-between gap-1.5 p-1.5 px-2 text-left text-ink font-normal cursor-default min-w-0 touch:min-h-12"
      classList={{
        'bg-hover': props.highlighted,
      }}
      onClick={() => props.row.choose()}
      onMouseEnter={() => props.onMouseEnter()}
    >
      <Show when={props.multiselect && props.row.checkbox}>
        <div class="shrink-0">
          <OptionCheckBox
            checked={false}
            multiselect
            visible={props.visibleCheckboxes}
          />
        </div>
      </Show>
      <div class="flex items-center gap-2 flex-1 min-w-0">
        <div class="size-4 shrink-0 flex items-center">
          <UserIcon
            id={emailToId(props.row.email)}
            name={props.row.email}
            size="sm"
            isDeleted={false}
            suppressClick={true}
          />
        </div>
        <span class="truncate min-w-0">{props.row.label}</span>
      </div>
    </div>
  );
}

/** The Agents section's row that sets up a new agent. */
export function CreateAgentRow(props: {
  label: string;
  highlighted: boolean;
  optionId?: string;
  multiselect: boolean;
  keyboardMode: boolean;
  onChoose: () => void;
  onMouseEnter: () => void;
}) {
  let row!: HTMLDivElement;
  createEffect(() => {
    if (props.highlighted && props.keyboardMode)
      row.scrollIntoView({ block: 'nearest' });
  });
  return (
    <div
      ref={row}
      data-create-agent
      id={props.optionId}
      role={props.optionId ? 'option' : 'button'}
      aria-selected={optionSelected({
        optionId: props.optionId,
        multiselect: props.multiselect,
        picked: false,
        highlighted: props.highlighted,
      })}
      class="group rounded-lg w-full flex items-center gap-2 p-1.5 px-2 text-left text-ink font-normal cursor-default min-w-0 touch:min-h-12"
      classList={{ 'bg-hover': props.highlighted }}
      onClick={() => props.onChoose()}
      onMouseEnter={() => props.onMouseEnter()}
    >
      <PlusIcon class="size-4 shrink-0 text-ink-muted" />
      <span class="truncate min-w-0">{props.label}</span>
    </div>
  );
}

/**
 * An Assignees list's Agents section: its heading and note, the agents, and
 * Create an agent. Nothing when it has neither agents nor that row.
 */
export function AgentSectionRows(props: {
  rows: readonly CombinedEntity[];
  /** The list index of the first agent. */
  start: number;
  /** A line above it, after the people. */
  separated: boolean;
  /** In a sheet, the agents may take more room. */
  fills: boolean;
  hint: (id: string) => string | undefined;
  selected: (id: string) => boolean;
  /** The list index of the highlighted row. */
  highlighted: number;
  /** A row's id as an option of the picker's listbox, by list index. */
  optionId: (index: number) => string | undefined;
  keyboardMode: boolean;
  multiselect: boolean;
  visibleCheckboxes?: boolean;
  inSheet: boolean;
  create?: { label: string };
  createIndex: number;
  onToggle: (entity: CombinedEntity) => void;
  onHover: (index: number) => void;
  onCreate: () => void;
}) {
  return (
    <Show when={props.rows.length > 0 || props.create}>
      <div
        data-agent-section
        class={cn(
          'flex shrink-0 flex-col',
          props.separated && 'mt-1 border-t border-edge-muted'
        )}
      >
        <div class="shrink-0 px-2 pt-2 pb-1 text-xs font-medium text-ink-muted">
          {t('agentAssignee.agents')}
        </div>
        <p class="shrink-0 px-2 pb-1.5 text-xs text-ink-muted">
          {t('agentAssignee.agentsNote')}
        </p>
        <div
          class={cn(
            'overflow-y-auto overflow-x-hidden touch:overscroll-none scrollbar-hidden',
            props.fills ? 'max-h-60' : 'max-h-42'
          )}
        >
          <For each={props.rows}>
            {(entity, offset) => {
              const index = () => props.start + offset();
              return (
                <PropertyEntityRow
                  entity={entity}
                  index={index()}
                  selected={props.selected(entity.id)}
                  highlighted={index() === props.highlighted}
                  optionId={props.optionId(index())}
                  keyboardMode={props.keyboardMode}
                  divider={false}
                  agentRow={{ hint: props.hint(entity.id) }}
                  multiselect={props.multiselect}
                  visibleCheckboxes={props.visibleCheckboxes}
                  inSheet={props.inSheet}
                  onToggle={() => props.onToggle(entity)}
                  onMouseEnter={() => props.onHover(index())}
                />
              );
            }}
          </For>
          <Show when={props.create}>
            {(create) => (
              <CreateAgentRow
                label={create().label}
                highlighted={props.createIndex === props.highlighted}
                optionId={props.optionId(props.createIndex)}
                multiselect={props.multiselect}
                keyboardMode={props.keyboardMode}
                onChoose={props.onCreate}
                onMouseEnter={() => props.onHover(props.createIndex)}
              />
            )}
          </Show>
        </div>
      </div>
    </Show>
  );
}
