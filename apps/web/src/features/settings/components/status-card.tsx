import { t } from '@app/lib/i18n';
import { TaskStatusIcon } from '@core/component/TaskStatusIcon';
import { COLOR_PALETTE } from '@core/constant/color-palette';
import HandleIcon from '@icon/system/regular/dots-six-vertical.svg';
import LockIcon from '@icon/system/regular/lock-simple.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import { Button, cn, Dropdown, Input, Tooltip } from '@ui';
import { createEffect, createSignal, For, onCleanup, Show } from 'solid-js';
import { Portal } from 'solid-js/web';
import { match } from 'ts-pattern';
import type { EditableStatus, StatusCategory } from '../core/status-editor';
import type { StatusDrag } from '../primitives/create-status-drag';

/** Category labels are translated where they render. */
export function categoryLabel(category: StatusCategory) {
  return match(category)
    .with('backlog', () => t('settingsTasks.categoryBacklog'))
    .with('unstarted', () => t('settingsTasks.categoryUnstarted'))
    .with('started', () => t('settingsTasks.categoryStarted'))
    .with('completed', () => t('settingsTasks.categoryCompleted'))
    .with('canceled', () => t('settingsTasks.categoryCanceled'))
    .exhaustive();
}

/** The category's glyph, in the status's own colour when it has one. */
export function StatusGlyph(props: { status: EditableStatus }) {
  return (
    <span
      class="flex size-4 shrink-0"
      style={props.status.color ? { color: props.status.color } : undefined}
    >
      <TaskStatusIcon
        status={{
          id: props.status.id,
          group: props.status.category,
          source_option_id: props.status.sourceOptionId,
        }}
        theme={props.status.color ? 'monochrome' : undefined}
        decorative
      />
    </span>
  );
}

/** The 6px accent dot after a changed row's name. */
export function UnsavedDot() {
  return (
    <span
      role="img"
      aria-label={t('settingsTasks.unsaved')}
      class="size-1.5 shrink-0 rounded-full bg-accent"
    />
  );
}

/** The category's own colour first, then the app's twelve. */
export function StatusColorChoices(props: {
  status: EditableStatus;
  onChange: (color: string | null) => void;
  /** Phone pages show the grid inline instead of in a menu. */
  inline?: boolean;
}) {
  const value = () => props.status.color ?? 'category';
  const swatch = (color: string | null) =>
    color === null ? (
      <StatusGlyph status={{ ...props.status, color: null }} />
    ) : (
      <span class="size-4 rounded-full" style={{ background: color }} />
    );
  const choices = () => [
    { value: 'category', color: null, name: t('settingsTasks.categoryColor') },
    ...COLOR_PALETTE.map((entry) => ({
      value: entry.color,
      color: entry.color,
      name: entry.name,
    })),
  ];
  return (
    <Show
      when={props.inline}
      fallback={
        <Dropdown.RadioGroup
          value={value()}
          onChange={(next) => props.onChange(next === 'category' ? null : next)}
          class="grid grid-cols-7 gap-1 p-1.5"
        >
          <For each={choices()}>
            {(choice) => (
              <Dropdown.RadioItem
                value={choice.value}
                aria-label={choice.name}
                class="size-9 justify-center p-0 data-checked:bg-accent-bg data-checked:ring-1 data-checked:ring-accent"
              >
                {swatch(choice.color)}
              </Dropdown.RadioItem>
            )}
          </For>
        </Dropdown.RadioGroup>
      }
    >
      <div
        role="radiogroup"
        aria-label={t('settingsTasks.color', { name: props.status.label })}
        class="grid grid-cols-7 gap-1"
      >
        <For each={choices()}>
          {(choice) => (
            <button
              type="button"
              role="radio"
              aria-checked={value() === choice.value}
              aria-label={choice.name}
              class="flex aspect-square items-center justify-center rounded-xl aria-checked:bg-accent-bg aria-checked:ring-1 aria-checked:ring-accent"
              onClick={() => props.onChange(choice.color)}
            >
              {swatch(choice.color)}
            </button>
          )}
        </For>
      </div>
    </Show>
  );
}

/** A category's small label with its plus control. */
export function StatusCategoryHeader(props: {
  category: StatusCategory;
  canEdit: boolean;
  /** False once the catalog holds as many custom statuses as it may. */
  canAdd: boolean;
  highlighted?: boolean;
  onAdd: () => void;
}) {
  return (
    <div class="flex h-6 items-center gap-0.5 pr-2 pl-[18px] touch:h-7">
      <span
        class={cn(
          'min-w-0 flex-1 truncate text-xs font-medium',
          props.highlighted ? 'text-ink' : 'text-ink-muted'
        )}
      >
        {categoryLabel(props.category)}
      </span>
      <Show when={props.canEdit}>
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label={t('settingsTasks.addStatus', {
            category: categoryLabel(props.category),
          })}
          disabled={!props.canAdd}
          tooltip={props.canAdd ? undefined : t('settingsTasks.statusLimit')}
          class="text-ink-extra-muted"
          onClick={() => props.onAdd()}
        >
          <PlusIcon class="size-3.5 touch:size-4" />
        </Button>
      </Show>
    </div>
  );
}

type RowHandle = {
  onPointerDown: (event: PointerEvent) => void;
};

/** The drag handle sits in the row's 12px left padding. */
export function StatusRowHandle(props: {
  name: string;
  handle: RowHandle;
  onMove: (direction: -1 | 1) => void;
}) {
  return (
    <button
      type="button"
      aria-label={t('settingsTasks.reorder', { name: props.name })}
      class={cn(
        'absolute top-1.5 left-0 flex h-7 w-2.5 cursor-grab touch-none items-center justify-center rounded-sm text-ink-extra-muted outline-none active:cursor-grabbing keyboard:focus-visible:ring-1 keyboard:focus-visible:ring-edge-focus',
        'opacity-0 group-hover/status-row:opacity-100 group-focus-within/status-row:opacity-100 touch:opacity-100'
      )}
      onKeyDown={(event) => {
        if (event.key !== 'ArrowUp' && event.key !== 'ArrowDown') return;
        event.preventDefault();
        props.onMove(event.key === 'ArrowUp' ? -1 : 1);
      }}
      {...props.handle}
    >
      <HandleIcon class="size-3.5 shrink-0" />
    </button>
  );
}

/** Delete, or the reason it is unavailable for a category's only status. */
export function StatusDeleteButton(props: {
  name: string;
  deletable: boolean;
  class?: string;
  onDelete: () => void;
}) {
  return (
    <Tooltip
      label={
        props.deletable
          ? t('settingsTasks.deleteStatus')
          : t('settingsTasks.categoryNeedsStatus')
      }
      tabIndex={props.deletable ? undefined : 0}
      class={props.class}
    >
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={t('settingsTasks.deleteNamed', { name: props.name })}
        disabled={!props.deletable}
        class="text-ink-extra-muted"
        onClick={() => props.onDelete()}
      >
        <TrashIcon class="size-3.5" />
      </Button>
    </Tooltip>
  );
}

/**
 * The status name: plain text until clicked, then an input in place. A new
 * row starts editing. Typing edits the draft; Escape puts back the name it
 * had, and leaving a new row empty removes it.
 */
function StatusName(props: {
  status: EditableStatus;
  canEdit: boolean;
  isNew: boolean;
  changed: boolean;
  onRename: (label: string) => void;
  onAbandon: () => void;
}) {
  const [editing, setEditing] = createSignal(
    props.isNew && !props.status.label
  );
  let original = props.status.label;
  let input: HTMLInputElement | undefined;

  const start = () => {
    if (!props.canEdit) return;
    original = props.status.label;
    setEditing(true);
  };
  const finish = (restore: boolean) => {
    if (!editing()) return;
    setEditing(false);
    const blank = !props.status.label.trim();
    if (props.isNew && (blank || (restore && !original))) {
      props.onAbandon();
      return;
    }
    if (restore || blank) props.onRename(original);
  };

  createEffect(() => {
    if (editing()) input?.focus();
  });

  return (
    <div class="flex min-w-0 items-center gap-1.5">
      <Show
        when={editing()}
        fallback={
          <button
            type="button"
            disabled={!props.canEdit}
            aria-label={
              props.canEdit
                ? t('settingsTasks.rename', { name: props.status.label })
                : undefined
            }
            class="flex h-7 min-w-0 items-center rounded-lg px-2 text-left text-base text-ink outline-none disabled:cursor-default keyboard:focus-visible:ring-1 keyboard:focus-visible:ring-edge-focus"
            onClick={start}
          >
            <span class="truncate">{props.status.label}</span>
          </button>
        }
      >
        <Input
          ref={input}
          type="text"
          variant="value"
          size="md"
          value={props.status.label}
          placeholder={t('settingsTasks.name')}
          aria-label={t('settingsTasks.name')}
          maxLength={200}
          class="w-64"
          onInput={(event) => props.onRename(event.currentTarget.value)}
          onBlur={() => finish(false)}
          onKeyDown={(event) => {
            if (event.key === 'Enter') {
              event.preventDefault();
              finish(false);
            } else if (event.key === 'Escape') {
              event.preventDefault();
              event.stopPropagation();
              finish(true);
            }
          }}
        />
      </Show>
      <Show when={props.changed}>
        <UnsavedDot />
      </Show>
    </div>
  );
}

/** One desktop row: handle, glyph with its colour menu, name, delete. */
export function StatusRow(props: {
  status: EditableStatus;
  canEdit: boolean;
  isNew: boolean;
  changed: boolean;
  deletable: boolean;
  handle: RowHandle;
  onMove: (direction: -1 | 1) => void;
  onRename: (label: string) => void;
  onColor: (color: string | null) => void;
  onDelete: () => void;
}) {
  return (
    <div
      data-status-row={props.status.id}
      class="group/status-row relative flex h-10 items-center gap-0.5 rounded-xl pr-2 pl-3 not-touch:hover:bg-list-hover"
    >
      <Show when={props.canEdit}>
        <StatusRowHandle
          name={props.status.label}
          handle={props.handle}
          onMove={props.onMove}
        />
      </Show>
      <Show
        when={props.canEdit}
        fallback={
          <span class="flex size-7 items-center justify-center">
            <StatusGlyph status={props.status} />
          </span>
        }
      >
        <Dropdown>
          <Dropdown.Trigger
            variant="ghost"
            size="icon-sm"
            aria-label={t('settingsTasks.color', { name: props.status.label })}
          >
            <StatusGlyph status={props.status} />
          </Dropdown.Trigger>
          <Dropdown.Content>
            <StatusColorChoices
              status={props.status}
              onChange={props.onColor}
            />
          </Dropdown.Content>
        </Dropdown>
      </Show>
      <StatusName
        status={props.status}
        canEdit={props.canEdit}
        isNew={props.isNew}
        changed={props.changed}
        onRename={props.onRename}
        onAbandon={props.onDelete}
      />
      <span class="flex-1" />
      <Show when={props.canEdit}>
        <StatusDeleteButton
          name={props.status.label}
          deletable={props.deletable}
          class="opacity-0 group-hover/status-row:opacity-100 group-focus-within/status-row:opacity-100 touch:opacity-100"
          onDelete={props.onDelete}
        />
      </Show>
    </div>
  );
}

/** Where a dragged row will land: accent when it may, neutral when refused. */
export function StatusDropSlot(props: { refused: boolean }) {
  return (
    <div
      aria-hidden="true"
      class={cn(
        'h-10 rounded-xl touch:h-13',
        props.refused ? 'bg-list-hover' : 'bg-accent-bg ring-1 ring-accent'
      )}
    />
  );
}

/** The lifted row follows the pointer above the page. */
export function LiftedStatusRow(props: {
  drag: StatusDrag;
  status: EditableStatus;
}) {
  return (
    <Portal>
      <div
        aria-hidden="true"
        class="menu-surface pointer-events-none fixed z-action-menu flex h-10 items-center gap-0.5 rounded-xl pl-3 touch:h-13"
        style={{
          top: `${props.drag.top}px`,
          left: `${props.drag.left}px`,
          width: `${props.drag.width}px`,
        }}
      >
        <span class="flex size-7 items-center justify-center">
          <StatusGlyph
            status={{ ...props.status, category: props.drag.target.category }}
          />
        </span>
        <span class="truncate px-2 text-base text-ink">
          {props.status.label}
        </span>
      </div>
    </Portal>
  );
}

/**
 * Cancel and Save for one card. While the card's end is below the fold the
 * footer sticks to the bottom of the scroll area with a line along its top.
 */
export function StatusCardFooter(props: {
  pending: boolean;
  canSave: boolean;
  error?: string;
  onCancel: () => void;
  onSave: () => void;
}) {
  const [stuck, setStuck] = createSignal(false);
  let end: HTMLDivElement | undefined;

  createEffect(() => {
    if (!end) return;
    const observer = new IntersectionObserver(([entry]) =>
      setStuck(
        !!entry && !entry.isIntersecting && entry.boundingClientRect.top > 0
      )
    );
    observer.observe(end);
    onCleanup(() => observer.disconnect());
  });

  return (
    <>
      <div
        data-stuck={stuck() || undefined}
        class="sticky bottom-0 z-10 flex min-h-7 items-center gap-1 bg-composer data-stuck:-mx-3 data-stuck:min-h-13 data-stuck:border-t data-stuck:border-border-secondary data-stuck:px-3 touch:data-stuck:min-h-15"
      >
        <p
          role={props.error ? 'alert' : undefined}
          class="min-w-0 flex-1 truncate pl-[18px] text-sm text-failure touch:line-clamp-2 touch:whitespace-normal touch:pl-5"
        >
          {props.error}
        </p>
        <Button
          variant="ghost"
          size="sm"
          disabled={props.pending}
          onClick={() => props.onCancel()}
        >
          {t('settingsTasks.cancel')}
        </Button>
        <Button
          variant="primary"
          size="sm"
          class="mr-2"
          disabled={!props.canSave}
          loading={props.pending}
          onClick={() => props.onSave()}
        >
          {t('settingsTasks.save')}
        </Button>
      </div>
      <div ref={end} class="h-px" />
    </>
  );
}

/**
 * A section's quiet label. A team card a member can't edit carries a lock
 * and one line saying who can.
 */
export function StatusSectionLabel(props: { label: string; locked: boolean }) {
  return (
    <div class="flex flex-col px-1">
      <div class="flex h-6 items-center gap-1.5 text-sm font-medium text-ink-muted">
        <span class="truncate">{props.label}</span>
        <Show when={props.locked}>
          <LockIcon class="size-3.5 shrink-0" aria-hidden="true" />
        </Show>
      </div>
      <Show when={props.locked}>
        <p class="text-xs text-ink-extra-muted">
          {t('settingsTasks.teamLocked')}
        </p>
      </Show>
    </div>
  );
}
