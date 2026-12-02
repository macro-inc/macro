import { t } from '@app/lib/i18n';
import CheckCircleFill from '@icon/system/fill/check-circle-fill.svg';
import CalendarIcon from '@icon/system/regular/calendar-blank.svg';
import ProhibitIcon from '@icon/system/regular/prohibit.svg';
import UserIcon from '@icon/system/regular/user.svg';
import { cn } from '@ui';
import { For, Match, Show, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import { readableDate } from '../core/dates';
import type { StepItem, StepStatus, WidgetOf } from '../view';
import { InlineText } from './InlineText';
import { WidgetFrame } from './WidgetFrame';

export type StepsProps = Omit<WidgetOf<'steps'>, 'type'>;

function statusName(status: StepStatus): string {
  return match(status)
    .with('done', () => t('generativeUi.stepDone'))
    .with('active', () => t('generativeUi.stepActive'))
    .with('todo', () => t('generativeUi.stepTodo'))
    .with('blocked', () => t('generativeUi.stepBlocked'))
    .exhaustive((): string => t('generativeUi.stepTodo'));
}

/**
 * A plan or checklist: each step with where it stands, who has it and when
 * it is due, joined down the left like a timeline. The header counts what
 * is done.
 */
export function Steps(props: StepsProps) {
  const done = () =>
    props.items.filter((item) => item.status === 'done').length;
  return (
    <WidgetFrame
      kind="steps"
      title={props.title}
      summary={props.summary}
      trailing={
        <span class="text-xs font-medium tabular-nums text-ink-muted">
          {t('generativeUi.stepsDone', {
            count: done(),
            total: props.items.length,
          })}
        </span>
      }
    >
      <ol class="flex min-w-0 flex-col">
        <For each={props.items}>
          {(item, index) => (
            <Step item={item} last={index() === props.items.length - 1} />
          )}
        </For>
      </ol>
    </WidgetFrame>
  );
}

function Step(props: { item: StepItem; last: boolean }) {
  const status = () => props.item.status;
  return (
    <li class="relative flex min-w-0 gap-3" data-status={status()}>
      <div class="flex w-5 shrink-0 flex-col items-center">
        <span class="flex h-5 items-center justify-center">
          <StatusIcon status={status()} />
        </span>
        <Show when={!props.last}>
          <span
            class={cn(
              'my-1 w-px flex-1',
              status() === 'done' ? 'bg-accent/40' : 'bg-edge-muted'
            )}
            aria-hidden="true"
          />
        </Show>
      </div>
      <div
        class={cn(
          'flex min-w-0 flex-1 flex-col gap-0.5',
          !props.last && 'pb-4'
        )}
      >
        <div class="flex min-w-0 flex-wrap items-baseline gap-x-2">
          <span
            class={cn(
              'min-w-0 text-sm leading-5 wrap-break-word',
              status() === 'done'
                ? 'text-ink-muted'
                : status() === 'active'
                  ? 'font-semibold text-ink'
                  : 'font-medium text-ink'
            )}
          >
            <InlineText text={props.item.title} />
          </span>
          <span
            class={cn(
              'text-xs font-medium',
              status() === 'blocked' && 'text-failure-ink',
              status() === 'active' && 'text-accent',
              (status() === 'done' || status() === 'todo') && 'sr-only'
            )}
          >
            {statusName(status())}
          </span>
        </div>
        <Show when={props.item.description}>
          <p class="text-xs leading-[18px] text-ink-muted wrap-break-word">
            <InlineText text={props.item.description} />
          </p>
        </Show>
        <Show when={props.item.owner || props.item.due}>
          <div class="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1 pt-0.5 text-xs text-ink-subtle">
            <Show when={props.item.owner}>
              <span class="inline-flex min-w-0 items-center gap-1">
                <UserIcon class="size-3.5 shrink-0" aria-hidden="true" />
                <span class="truncate">
                  <InlineText text={props.item.owner} />
                </span>
              </span>
            </Show>
            <Show when={props.item.due}>
              <span class="inline-flex min-w-0 items-center gap-1">
                <CalendarIcon class="size-3.5 shrink-0" aria-hidden="true" />
                <span class="truncate">
                  {readableDate(props.item.due ?? '')}
                </span>
              </span>
            </Show>
          </div>
        </Show>
      </div>
    </li>
  );
}

function StatusIcon(props: { status: StepStatus }) {
  return (
    <Switch
      fallback={
        <span
          class="size-3.5 rounded-full border-[1.5px] border-ink-extra-muted"
          aria-hidden="true"
        />
      }
    >
      <Match when={props.status === 'done'}>
        <CheckCircleFill class="size-4 text-accent" aria-hidden="true" />
      </Match>
      <Match when={props.status === 'active'}>
        <span
          class="relative flex size-3.5 items-center justify-center rounded-full border-[1.5px] border-accent"
          aria-hidden="true"
        >
          <span class="size-1.5 rounded-full bg-accent" />
        </span>
      </Match>
      <Match when={props.status === 'blocked'}>
        <ProhibitIcon class="size-4 text-failure" aria-hidden="true" />
      </Match>
    </Switch>
  );
}
