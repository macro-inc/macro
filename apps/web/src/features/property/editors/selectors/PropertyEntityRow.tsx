import { t } from '@app/lib/i18n';
import { UserIcon } from '@core/component/UserIcon';
import { isBotPrincipalId } from '@core/constant/macroAgent';
import { emailToId, getShownEmailFor } from '@core/user';
import { Entity, type EntityData } from '@entity';
import CheckIcon from '@icon/system/regular/check.svg';
import LockIcon from '@icon/system/regular/lock.svg';
import {
  isAccessiblePreviewItem,
  isPreviewItemNoAccess,
  useItemIdentityQuery,
} from '@queries/preview';
import { InlineCheckbox } from '@ui';
import { createEffect, createMemo, type JSX, Show } from 'solid-js';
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

  const data = entity.data;
  if (data.type === 'email') {
    return data.name ?? 'No Subject';
  }
  return data.name ?? '';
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
  multiselect: boolean;
  visibleCheckboxes?: boolean;
  inSheet: boolean;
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
        role={props.inSheet ? 'checkbox' : undefined}
        aria-checked={props.inSheet ? props.selected : undefined}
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
              when={props.entity.kind === 'entity'}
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
              <Show
                when={!taskUnavailable()}
                fallback={<LockIcon class="size-4 text-ink-muted" />}
              >
                <Entity.Icon entity={props.entity.data as EntityData} />
              </Show>
            </Show>
          </div>
          <span class="truncate min-w-0 max-w-full">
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
                      <Show when={parts().email}>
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
          </span>
          {props.accessory}
          <Show when={isBotPrincipalId(props.entity.id)}>
            <span class="shrink-0 text-xs text-ink-muted">Agent</span>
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
  onMouseEnter: () => void;
}) {
  return (
    <div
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
