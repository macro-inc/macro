import { t } from '@app/lib/i18n';
import { Layout as EntityLayout } from '@entity/core/Layout';
import { Slot as EntitySlot } from '@entity/core/Slot';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import { Badge, cn, ToggleSwitch, Tooltip } from '@ui';
import { type JSX, type ParentProps, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { match } from 'ts-pattern';
import { canToggleRoutine } from '../core/routine-menu';
import type { TriggerKind } from '../core/routine-triggers';
import type { RoutineRow } from '../core/types';
import { triggerKindIcon } from './routine-trigger-icons';

/**
 * Shared geometry keeps routine properties aligned with their column headers:
 * name, trigger, steps, last run, and the on/off switch at the end. A narrow
 * list (a phone) drops the headers, Trigger and Steps.
 */
export function RoutineRowLayout(
  props: ParentProps<Pick<JSX.HTMLAttributes<HTMLDivElement>, 'class' | 'role'>>
) {
  return (
    <EntityLayout
      role={props.role}
      class={cn(
        'grid min-h-11 min-w-[760px] grid-cols-[minmax(14rem,1.6fr)_minmax(11rem,1fr)_minmax(11rem,1fr)_minmax(9rem,12rem)_2.25rem] items-center gap-4 px-3 @max-[760px]/routines:min-w-0 @max-[760px]/routines:grid-cols-[minmax(0,1fr)_minmax(0,auto)_2.25rem]',
        props.class
      )}
    >
      {props.children}
    </EntityLayout>
  );
}

function TriggerIcon(props: { kind?: TriggerKind }) {
  return (
    <Dynamic
      component={triggerKindIcon(props.kind)}
      aria-hidden="true"
      class="size-4 shrink-0 text-ink-muted"
    />
  );
}

function Cell(props: ParentProps<{ label: string; class?: string }>) {
  return (
    <EntitySlot
      role="cell"
      class={cn('min-w-0 text-[13px] text-ink-muted', props.class)}
    >
      <Tooltip label={props.label} class="min-w-0 max-w-full">
        <span class="flex min-w-0 items-center gap-1.5">{props.children}</span>
      </Tooltip>
    </EntitySlot>
  );
}

export function RoutineListRow(props: {
  row: RoutineRow;
  pending: boolean;
  onOpen: (id: string, history?: boolean) => void;
  onToggle: (row: RoutineRow) => void;
  /** Whether the routines its runs created show under it; absent when it has none. */
  expanded?: boolean;
  onExpand?: (expanded: boolean) => void;
  /** A routine another routine's run created, shown under that routine. */
  nested?: boolean;
  /** Keep room for the caret, so names line up with rows that have one. */
  caretGutter?: boolean;
  /** What it spent on AI lately, e.g. "6.4% · 30d". */
  usage?: string;
}) {
  const toggleDisabled = () => !canToggleRoutine(props.row, props.pending);
  const toggleDescription = () => {
    if (props.pending) return t('routinesList.saving');
    if (!props.row.enabled && props.row.status === 'Completed')
      return t('routinesList.updateScheduleFirst');
    if (!props.row.enabled && props.row.status === 'Running')
      return t('routinesList.waitForRun');
    if (!props.row.enabled && props.row.pausedByParent)
      return t('subRoutines.pausedWithParent');
    return props.row.enabled
      ? t('routinesList.turnOff')
      : t('routinesList.turnOn');
  };
  const doesLabel = () =>
    props.row.ai ? `${props.row.ai} · ${props.row.does}` : props.row.does;

  return (
    <div
      role="row"
      data-press-surface
      class={cn(
        // Highlighted while its context menu is open, as when focused.
        'soup-list-entity @container/entity mx-1 min-w-[760px] rounded-xl hover:bg-list-hover focus-within:bg-list-highlighted group-data-expanded/routine-menu:bg-list-highlighted @max-[760px]/routines:min-w-0',
        !props.row.enabled && 'opacity-60'
      )}
      onClick={() => props.onOpen(props.row.id)}
    >
      <RoutineRowLayout class="px-2 text-sm">
        <EntitySlot
          role="cell"
          class={cn(
            'flex min-w-0 items-center gap-3 py-2',
            props.nested && 'pl-7'
          )}
        >
          <Show
            when={props.onExpand}
            fallback={
              <Show when={props.caretGutter}>
                <span aria-hidden="true" class="-ml-1 size-5 shrink-0" />
              </Show>
            }
          >
            {(expand) => (
              <button
                type="button"
                aria-expanded={props.expanded}
                aria-label={t('subRoutines.toggle', {
                  count: props.row.children.length,
                })}
                class="-ml-1 flex size-5 shrink-0 items-center justify-center rounded-md text-ink-muted outline-none hover:bg-ink/10 focus-visible:bg-ink/10"
                onClick={(event) => {
                  event.stopPropagation();
                  expand()(!props.expanded);
                }}
              >
                <CaretRightIcon
                  class={cn(
                    'size-3 transition-transform',
                    props.expanded && 'rotate-90'
                  )}
                />
              </button>
            )}
          </Show>
          <TriggerIcon kind={props.row.whenKind} />
          <span class="flex min-w-0 flex-col">
            <Tooltip label={props.row.name} class="min-w-0 max-w-full">
              <button
                type="button"
                class="block min-w-0 max-w-full truncate text-left font-medium text-ink outline-none focus-visible:underline"
              >
                {props.row.name}
              </button>
            </Tooltip>
            <Show when={!props.expanded && props.row.children.length > 0}>
              <span class="truncate text-[13px] text-ink-extra-muted">
                {t('subRoutines.count', {
                  count: props.row.children.length,
                })}
              </span>
            </Show>
            <Show when={props.row.description}>
              {(description) => (
                <span class="truncate text-[13px] text-ink-muted">
                  {description()}
                </span>
              )}
            </Show>
          </span>
        </EntitySlot>
        <Cell
          label={props.row.whenDetails ?? props.row.when}
          class="@max-[760px]/routines:hidden"
        >
          <span class="truncate">{props.row.when}</span>
        </Cell>
        <Cell label={doesLabel()} class="@max-[760px]/routines:hidden">
          <Show when={props.row.ai}>
            {(chip) => (
              <Badge variant="accent" size="xs">
                {chip()}
              </Badge>
            )}
          </Show>
          <span class="truncate">{props.row.does}</span>
        </Cell>
        <Show
          when={props.row.lastRun}
          fallback={
            <EntitySlot
              role="cell"
              class="min-w-0 text-[13px] text-ink-extra-muted"
            >
              {t('routinesList.notRunYet')}
            </EntitySlot>
          }
        >
          {(run) => (
            <Cell label={`${run().at} · ${run().summary}`}>
              <span
                aria-hidden="true"
                class={cn(
                  'size-2 shrink-0 rounded-full',
                  // Skipped and changed-nothing runs aren't successes.
                  match(run().outcome)
                    .with('succeeded', () => 'bg-success')
                    .with('failed', () => 'bg-failure')
                    .with(
                      'skipped',
                      'stopped',
                      'nothing',
                      'running',
                      () => 'bg-ink-extra-muted'
                    )
                    .exhaustive()
                )}
              />
              <span class="truncate">
                {run().at}
                {/* A phone shows when it ran; the summary needs the room. */}
                <span class="@max-[760px]/routines:hidden">
                  {' '}
                  · {run().summary}
                </span>
              </span>
              <Show when={props.usage}>
                {(usage) => (
                  <span class="ml-auto shrink-0 tabular-nums">{usage()}</span>
                )}
              </Show>
            </Cell>
          )}
        </Show>
        {/* The switch acts on the routine without opening it. */}
        <EntitySlot
          role="cell"
          class="flex justify-end"
          onClick={(event: MouseEvent) => event.stopPropagation()}
        >
          <Tooltip label={toggleDescription()}>
            <ToggleSwitch
              label={t('routinesList.enabledFor', { name: props.row.name })}
              labelClass="sr-only"
              aria-busy={props.pending}
              checked={props.row.enabled}
              disabled={toggleDisabled()}
              onChange={() => props.onToggle(props.row)}
            />
          </Tooltip>
        </EntitySlot>
      </RoutineRowLayout>
    </div>
  );
}
